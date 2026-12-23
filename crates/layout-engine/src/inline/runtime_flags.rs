//! Process-lifetime IFC feature switches with a live rollback path.

use std::sync::LazyLock;

static SNAPSHOT_ENABLED: LazyLock<bool> = LazyLock::new(|| default_on("ZW_IFC_ENV_SNAPSHOT"));
static RESIDUAL_SNAPSHOT_ENABLED: LazyLock<bool> = LazyLock::new(|| default_on("ZW_LAYOUT_RESIDUAL_ENV_SNAPSHOT"));

pub(super) fn plaintext_line_direction() -> bool {
    static VALUE: LazyLock<bool> = LazyLock::new(|| default_on("ZW_PLAINTEXT_LINE_DIRECTION"));
    selected(*VALUE, || default_on("ZW_PLAINTEXT_LINE_DIRECTION"))
}

/// R5087（CSS2 §10.8.1 leading）：strut half-leading 允许为负（line-height < 字体
/// content 高时字形越出行盒顶 = bleed）。default-on，`ZW_STRUT_NEG_LEADING=0` 回退钳制。
pub(super) fn strut_neg_leading() -> bool {
    static VALUE: LazyLock<bool> = LazyLock::new(|| default_on("ZW_STRUT_NEG_LEADING"));
    selected(*VALUE, || default_on("ZW_STRUT_NEG_LEADING"))
}

/// R5492（CSS2 §9.4.2 × §10.6.3）：普通块零行盒 auto 高 strut/0 二分——行内流含
/// 非零水平 mpb 行内部分 → 容器 strut（R5298 捕获值）计入块高，否则 0（float
/// 不计入普通块高）。取代 R5470 的 float_bottom 近似（其「恒久保留」立场已被
/// chromium oracle 行盒存在性二分证伪）。default-on，
/// `ZW_INLINE_ZEROBOX_STRUT=0` 回退 float_bottom 近似。
pub(super) fn inline_zerobox_strut() -> bool {
    static VALUE: LazyLock<bool> = LazyLock::new(|| default_on("ZW_INLINE_ZEROBOX_STRUT"));
    selected(*VALUE, || default_on("ZW_INLINE_ZEROBOX_STRUT"))
}

/// R5501（CSS2 §9.4.2 RTL 行内盒序）：段落基方向 RTL 时激活段落级 UBA（无需 RTL
/// 脚本信号；纯 ASCII/原子盒 RTL 页 chromium oracle V1/V4/v6 实证整行 item 序
/// 反转），且行级 L2 序列重排把无 level 数据片段（原子 inline 盒）按基 level（=1）
/// 参与序列。default-on，`ZW_PARA_BIDI_BOX_LEVEL=0` 回退旧门（RTL 脚本/控制符
/// 信号才激活、无 level 片段恒序列边界）。
pub(super) fn para_bidi_box_level() -> bool {
    static VALUE: LazyLock<bool> = LazyLock::new(|| default_on("ZW_PARA_BIDI_BOX_LEVEL"));
    selected(*VALUE, || default_on("ZW_PARA_BIDI_BOX_LEVEL"))
}

pub(super) fn debug_ifc() -> bool {
    static VALUE: LazyLock<bool> = LazyLock::new(|| std::env::var("ZW_DEBUG_IFC").is_ok());
    selected(*VALUE, || std::env::var("ZW_DEBUG_IFC").is_ok())
}

pub(super) fn br_ifc_line() -> bool {
    static VALUE: LazyLock<bool> = LazyLock::new(|| default_on("ZW_BR_IFC_LINE"));
    selected(*VALUE, || default_on("ZW_BR_IFC_LINE"))
}

/// R5322（CSS Text 3 §5.2 / CSS2 §10.8.1）：pre/pre-line 的 `\n` 强制断行空行
/// 写回 strut 行盒 height（与 R1286 `<br>` 空行同构），空行 strut 取容器 used
/// line-height（R5298 捕获）而非硬编码 20px。default-on；
/// `ZW_PRE_NEWLINE_STRUT=0` 回退旧行为（不写 height + 20px）。
pub(super) fn pre_newline_strut() -> bool {
    static VALUE: LazyLock<bool> = LazyLock::new(|| default_on("ZW_PRE_NEWLINE_STRUT"));
    selected(*VALUE, || default_on("ZW_PRE_NEWLINE_STRUT"))
}

/// R5342（css-overflow-4 §block-ellipsis）：line-clamp 截断后，末保留行的内容被
/// ellipsis **整行置换**时行盒改写为 strut（高度 = 容器 used line-height，R5298
/// 捕获），不再由被置换内容撑高（block-ellipsis-018 判例：span 1.5em 溢出长词整行
/// 被置换，行盒 37.5→25）。default-on；`ZW_CLAMP_STRUT=0` 回退旧行为（行盒保持
/// 内容高度）。置换内容的片段存储/绘制语义不变（paint 侧 ellipsis 域）。
pub(super) fn clamp_strut_displaced() -> bool {
    static VALUE: LazyLock<bool> = LazyLock::new(|| default_on("ZW_CLAMP_STRUT"));
    selected(*VALUE, || default_on("ZW_CLAMP_STRUT"))
}

/// R5449（css-overflow-4 §block-ellipsis / css-text-3 §3.1.4 hangable whitespace）：
/// line-clamp 截断生效后，末保留行的 hangable 尾随空格不进 ellipsis 前内容——纯空白
/// run 清零（无字形零推进）、混合 run 剪尾随空格并收缩 width（x 不动：R1338 对齐口径
/// 已排除 hang 宽，位置中性）。block-ellipsis-032 判例：pre-wrap 悬挂空格 span 残留
/// ellipsis 前露红底。default-on；`ZW_CLAMP_HANG_TRIM=0` 回退不剪（旧行为）。
pub(super) fn clamp_hang_trim() -> bool {
    static VALUE: LazyLock<bool> = LazyLock::new(|| default_on("ZW_CLAMP_HANG_TRIM"));
    selected(*VALUE, || default_on("ZW_CLAMP_HANG_TRIM"))
}

pub(super) fn skip_oof() -> bool {
    static VALUE: LazyLock<bool> = LazyLock::new(|| default_on("ZW_IFC_SKIP_OOF"));
    selected(*VALUE, || default_on("ZW_IFC_SKIP_OOF"))
}

pub(super) fn line_clamp() -> bool {
    static VALUE: LazyLock<bool> = LazyLock::new(|| default_on("ZW_LINE_CLAMP"));
    selected(*VALUE, || default_on("ZW_LINE_CLAMP"))
}

/// R3779b：float 子在 IFC 内不发占位 Br（无 R1286 幽灵空行）。default-on；
/// `ZW_FLOAT_NO_GHOST_LINE=0` 回退旧行为（float → Br + 行首空行 strut）。
pub(super) fn float_no_ghost_line() -> bool {
    static VALUE: LazyLock<bool> = LazyLock::new(|| default_on("ZW_FLOAT_NO_GHOST_LINE"));
    selected(*VALUE, || default_on("ZW_FLOAT_NO_GHOST_LINE"))
}

pub(super) fn inline_box_recurse() -> bool {
    static VALUE: LazyLock<bool> = LazyLock::new(|| default_on("ZW_INLINE_BOX_RECURSE"));
    selected(*VALUE, || default_on("ZW_INLINE_BOX_RECURSE"))
}

/// R5235：R1576 递归臂触发集信号（paint Path B 空 styles 镜像分叉）。default-on；
/// `ZW_NESTED_ATOMIC_SIGNAL=0` 回退旧行为（记录与消费同关）。
pub(super) fn nested_atomic_signal() -> bool {
    static VALUE: LazyLock<bool> = LazyLock::new(|| default_on("ZW_NESTED_ATOMIC_SIGNAL"));
    selected(*VALUE, || default_on("ZW_NESTED_ATOMIC_SIGNAL"))
}

pub(super) fn prewrap_hang() -> bool {
    static VALUE: LazyLock<bool> = LazyLock::new(|| default_on("ZW_PREWRAP_HANG"));
    selected(*VALUE, || default_on("ZW_PREWRAP_HANG"))
}

/// R4345：CJK 逐字符断词**连续模式** default-on——per-CJK-char 词不再追加尾部空格
/// （旧 opt-in 模式下每 CJK 字符隐含 0.25em 词间 advance（16px 字号 = 4px），虚增行宽
/// 致 line-break 族 18 案在 10.2em 容器 8 字即断，chromium 10 字收敛——css-text-3
/// 「CJK 字符间无词间距」语义）。旧 blocker（park 时「全局启用 welcome +6.7pp」）
/// 已失效：ZRG-2026-08-15 advance 同源（generic→hmtx / 显式 face→shaping）后
/// welcome 20.30%→20.00% 反而改善。`ZW_CJK_CONTIGUOUS=0` 回退旧尾空格模式。
pub(super) fn cjk_contiguous() -> bool {
    static VALUE: LazyLock<bool> = LazyLock::new(|| default_on("ZW_CJK_CONTIGUOUS"));
    selected(*VALUE, || default_on("ZW_CJK_CONTIGUOUS"))
}

/// R646（css-text-3 §5.2 + UAX#14 BA 类）：BA 后断字符（U+2010/2013/058A/
/// danda/词分隔符系，见 `is_uax14_break_after`）词内子分词建立后断机会——
/// normal 臂 BA 前缀词元 flush（BA 附着词尾，零注空格）、preserve 臂同形
/// flush-keep。断点仅新增于 BA 之后，advance 无注入（R4345 cjk_contiguous
/// 同款「断行机会不等于词间距」语义）。default-on；`ZW_UAX14_BA_BREAK=0`
/// 回退 BA 无机会旧行为。
pub(super) fn uax14_ba_break() -> bool {
    static VALUE: LazyLock<bool> = LazyLock::new(|| default_on("ZW_UAX14_BA_BREAK"));
    selected(*VALUE, || default_on("ZW_UAX14_BA_BREAK"))
}

/// k38363（css-text-3 §5.3）：line-break 档位行首禁断——strict 档小假名起始符/
/// 破折号系（is_lb_start_forbidden_strict）、normal 档 IN/iteration 系
///（is_lb_start_forbidden_normal）在 CJK 子分词臂做禁断粘合（禁断对两端并入
/// 同一词元＝对内无断点机会，advance 无注入）。Auto/loose 零影响。default-on；
/// `ZW_LB_GRADE_FORBID=0` 回退无禁断旧行为。
pub(super) fn lb_grade_forbid() -> bool {
    static VALUE: LazyLock<bool> = LazyLock::new(|| default_on("ZW_LB_GRADE_FORBID"));
    selected(*VALUE, || default_on("ZW_LB_GRADE_FORBID"))
}

/// R5161（css-text-3 §5.2 / UAX#14）：跨 run 词中拼接边界无软换行机会——
/// `PASS<span>FAIL</span>` 的 S|F 边界（无空白相邻的字母对）不构成断点，FAIL 随前词
/// 横向溢出而非折行（旧实现逐 run 独立断行，4ch 容器内 FAIL 误折第 2 行红底外露，
/// contain-paint-047 族）。default-on，`ZW_CROSS_RUN_GLUE=0` 回退逐 run 独立断行。
pub(super) fn cross_run_glue() -> bool {
    static VALUE: LazyLock<bool> = LazyLock::new(|| default_on("ZW_CROSS_RUN_GLUE"));
    selected(*VALUE, || default_on("ZW_CROSS_RUN_GLUE"))
}

/// R5165（css-text-3 §5.5 line-break-details + UAX #14 GL/WJ/ZWJ）：原子 inline 与
/// 相邻 GL/WJ/ZWJ 类字符（U+00A0 web-compat 例外除外）间**无软换行机会**——前邻 GL
/// 的原子盒不因 fit 门折入新行、后邻 GL 的首词不脱离原子折行（spec 语义为横向溢出，
/// chromium 同；line-breaking-atomic-003/004/018/019 族：NNBSP/FIGURE SPACE 邻原子
/// 被误折第 2 行，透明 span 露红底 2.0833%）。GL 身份经 `InlineBlockBox::prev_char_gl`
/// /`next_char_gl` 旁带（§3 折叠吸收后断行层不可见，collect 期在原始 DOM 文本上判定）。
/// default-on，`ZW_ATOMIC_GL_NO_BREAK=0` 回退无条件原子 fit 折行。
pub(super) fn atomic_gl_no_break() -> bool {
    static VALUE: LazyLock<bool> = LazyLock::new(|| default_on("ZW_ATOMIC_GL_NO_BREAK"));
    selected(*VALUE, || default_on("ZW_ATOMIC_GL_NO_BREAK"))
}

pub(super) fn bidi_fragment_source() -> bool {
    static VALUE: LazyLock<bool> = LazyLock::new(|| default_on("ZW_BIDI_FRAGMENT_SOURCE"));
    selected(*VALUE, || default_on("ZW_BIDI_FRAGMENT_SOURCE"))
}

/// R5246：U+2028 LS / U+2029 PS 进 white-space 强制断行字符类（pre/pre-line 下与
/// `\n` 同为强制断行点，本体不渲染；css-writing-modes-3 §2.2 / css-text-3 §5.2）。
/// default-on，`ZW_FORCED_BREAK_LS_PS=0` 回退既有折叠为空格行为。
pub(super) fn forced_break_ls_ps_enabled() -> bool {
    static VALUE: LazyLock<bool> = LazyLock::new(|| default_on("ZW_FORCED_BREAK_LS_PS"));
    selected(*VALUE, || default_on("ZW_FORCED_BREAK_LS_PS"))
}

/// R4398 竖排镜像（css-text-3 §3.1 / §5.2）：竖排 IFC 折列消费 `\n` 强制断列标记
/// ——水平域 break_items_into_lines 已有空词标记消费臂（pre/pre-line 多行各成行），
/// 竖排 break_items_into_columns 旧径无对应消费点，标记词静默丢弃致多行 pre 塌缩
/// 单列（R5467 挂账⑥：不定深 pre chrome 3 列 60 vs ZW 单列 138 实证）。空列 strut
/// = 行高列宽（R5322 竖排镜像，中段空行计入列数，chrome oracle `a\n\nb` 3 列 60
/// 实证；尾空列由折列 flush 非空门裁除，chrome `a\n` 1 列实证）。default-on；
/// `ZW_VERTICAL_FORCED_BREAK=0` 回退标记丢弃旧行为。
pub(super) fn vertical_forced_break() -> bool {
    static VALUE: LazyLock<bool> = LazyLock::new(|| default_on("ZW_VERTICAL_FORCED_BREAK"));
    selected(*VALUE, || default_on("ZW_VERTICAL_FORCED_BREAK"))
}

/// R5249：element-first 首槽 spacer——walk 站位上首内容为元素子时，外层自身
/// ml+pl（R4332 折入含 border advance）以空文本零宽 run（归因外层自身）落首槽，
/// fold 仍落自名 run、盒 x 主臂检测式不变（position-relative-033-ref：外 span
/// 首内容 color 分歧内层 span，fold 整体丢失内容 −2px 实证）。CSS2 §10.2/§8.4：
/// inline 水平 margin/padding 参与推进，不因首内容是元素子而失效。
/// default-on，`ZW_INLINE_ELEMENT_FIRST_SPACER=0` 回退首槽被元素 run 消耗行为。
pub(super) fn element_first_spacer() -> bool {
    static VALUE: LazyLock<bool> = LazyLock::new(|| default_on("ZW_INLINE_ELEMENT_FIRST_SPACER"));
    selected(*VALUE, || default_on("ZW_INLINE_ELEMENT_FIRST_SPACER"))
}

pub(super) fn bidi_mirroring() -> bool {
    static VALUE: LazyLock<bool> = LazyLock::new(|| default_on("ZW_BIDI_MIRRORING"));
    selected(*VALUE, || default_on("ZW_BIDI_MIRRORING"))
}

pub(super) fn bidi_override() -> bool {
    static VALUE: LazyLock<bool> = LazyLock::new(|| default_on("ZW_BIDI_OVERRIDE"));
    selected(*VALUE, || default_on("ZW_BIDI_OVERRIDE"))
}

pub(super) fn font_size_adjust_normal_line() -> bool {
    static VALUE: LazyLock<bool> = LazyLock::new(|| default_on("ZW_FONT_SIZE_ADJUST_NORMAL_LINE"));
    residual_selected(*VALUE, || default_on("ZW_FONT_SIZE_ADJUST_NORMAL_LINE"))
}

pub(super) fn font_face_size_adjust_normal_line() -> bool {
    static VALUE: LazyLock<bool> = LazyLock::new(|| default_on("ZW_FONT_FACE_SIZE_ADJUST_NORMAL_LINE"));
    residual_selected(*VALUE, || default_on("ZW_FONT_FACE_SIZE_ADJUST_NORMAL_LINE"))
}

pub(super) fn content_visibility() -> bool {
    static VALUE: LazyLock<bool> = LazyLock::new(|| default_on("ZW_CONTENT_VISIBILITY"));
    residual_selected(*VALUE, || default_on("ZW_CONTENT_VISIBILITY"))
}

pub(super) fn shaped_advance_trace() -> bool {
    static VALUE: LazyLock<bool> = LazyLock::new(|| opt_in("ZW_SHAPED_ADVANCE_TRACE"));
    residual_selected(*VALUE, || opt_in("ZW_SHAPED_ADVANCE_TRACE"))
}

pub(super) fn shaped_fallback() -> bool {
    static VALUE: LazyLock<bool> = LazyLock::new(|| opt_in("ZW_SHAPED_FALLBACK"));
    residual_selected(*VALUE, || opt_in("ZW_SHAPED_FALLBACK"))
}

/// R4374/R4376：CJK 回退字体垂直度量参与行盒——run 各字符实际使用字体（per-char
/// 回退链）的 ascent/descent max 撑开行盒（chromium CSS2 §10.8.1 各 inline box 按
/// 自身字体度量分布；NotoSansCJK hhea 1.448em > 主字体 strut 1.164em）。
/// **R4376 默认 on**：oracle +12/+13 且 0 目录下滑、product-smoke welcome
/// 19.95%→15.40%、corpus −6（−9/+3，counter-styles 墙 20 案已由 R4375 marker 基线
/// 同步收复）；`ZW_FALLBACK_LINE_METRICS=0` 回退旧行为。
pub(super) fn fallback_line_metrics() -> bool {
    static VALUE: LazyLock<bool> = LazyLock::new(|| default_on("ZW_FALLBACK_LINE_METRICS"));
    residual_selected(*VALUE, || default_on("ZW_FALLBACK_LINE_METRICS"))
}

/// R5147：per-font 行度量整数化（Blink `SimpleFontData` 对 ascent/descent 逐项取整，
/// `line-height:normal` 与回退链行盒贡献恒整数——chromium 实测 quotes-025 CJK 行
/// 46.336→46、p3 y 179.336→179 逐像素一致）。**R5147 默认 on**：corpus 1,159→1,156
/// 翻绿 3（quotes-025/026/027 全 0.00%）+ strict 口径 +29 案、零新增红零 churn；
/// `ZW_INT_FONT_METRICS=0` 回退原始分数度量。
///
/// R5147 同轮扩展（同旗标）：常数比率 `line-height:normal` 路径（`fs × 1.164`，
/// provider 未命中臂）floor 整数化纳入——16px serif 18.624→18 = chromium 实测 p 高
/// （fill-001 div top 分数相位消除，0.00% 翻绿）。corpus 1,156→1,146（+14/−4）、
/// strict 口径 9,222→9,760、product-smoke welcome 17.43→17.07%（vs 关闭 18.17%；
/// 15.35→18.17 台阶 = welcome.html +42 行 × 陈旧 oracle，ZRG-2026-10-16-01 定谳
/// 非渲染回归，oracle 重录待用户放行）。round 变体 corpus/welcome
/// 双劣已 refute（1,148 / 17.63%）。clamp 行数估记 `container_used_line_height_px`
/// **不**整数化——分数 18.624 与 ref 自洽（auto-039/040/043/044 实证，整数化 +4 红）。
pub(super) fn int_font_metrics() -> bool {
    static VALUE: LazyLock<bool> = LazyLock::new(|| default_on("ZW_INT_FONT_METRICS"));
    selected(*VALUE, || default_on("ZW_INT_FONT_METRICS"))
}

fn default_on(name: &str) -> bool {
    std::env::var(name).as_deref() != Ok("0")
}

/// s387（whatwg/html#3748 / bugzil.la/2028130 收敛语义，IFC 收集侧）：select 内
/// option/optgroup 收集抑制——author display 声明覆盖 R1679 UA `display:none` 后
/// contents/inline 形态 option 仍经 IFC 收集物化元素键控盒（上游 closed select
/// 位於 display:none picker 子树，无论 author 声明为何都无盒）。与 R1679 抑制、
/// tree.rs build_subtree 汇聚点臂同 gate（`ZW_SELECT_SUPPRESS_OPTIONS=0` 回退）。
/// driving: WPT select-option-display-inherit 子测 3。default-on。
pub(super) fn select_options_suppress() -> bool {
    static VALUE: LazyLock<bool> = LazyLock::new(|| default_on("ZW_SELECT_SUPPRESS_OPTIONS"));
    selected(*VALUE, || default_on("ZW_SELECT_SUPPRESS_OPTIONS"))
}

/// k38413（css-text-4 §white-space break-spaces × css-sizing-3 min-content）：
/// preserve 分词的空格贴**前单元**（"X␣␣É"→["X␣","␣","É"]，断点在空格后）——
/// 旧独立 " " 词形让 MinContent 贪心在空格**前**落界，"X␣" 被拆 → min-content
/// 虚低（ws021 narrow break-spaces 内容案：'X ' 20 应 20 恰过、'X É' got 10 应
/// 20）。仅 run 显式 `ws_override` 判定为 break-spaces 语义（preserve＋可断行＋
/// 非悬挂）时贴；None-override 回退 run（容器级标志近似/直接构造 IFC）与
/// pre-wrap 悬挂空格维持独立词形（悬挂剔除面归 k38413 测量臂）。default-on；
/// `ZW_WS_BREAKSPACES_SPACE_GLUE=0` 回退独立词形。
pub(super) fn ws_breakspaces_space_glue() -> bool {
    static VALUE: LazyLock<bool> = LazyLock::new(|| default_on("ZW_WS_BREAKSPACES_SPACE_GLUE"));
    selected(*VALUE, || default_on("ZW_WS_BREAKSPACES_SPACE_GLUE"))
}

fn opt_in(name: &str) -> bool {
    std::env::var(name).as_deref() == Ok("1")
}

#[inline]
fn selected(cached: bool, live: impl FnOnce() -> bool) -> bool {
    select_value(*SNAPSHOT_ENABLED, cached, live)
}

#[inline]
fn residual_selected(cached: bool, live: impl FnOnce() -> bool) -> bool {
    select_value(*RESIDUAL_SNAPSHOT_ENABLED, cached, live)
}

#[inline]
fn select_value(snapshot_enabled: bool, cached: bool, live: impl FnOnce() -> bool) -> bool {
    if snapshot_enabled { cached } else { live() }
}

/// R5068（CSS 2.1 §8.3）：inline 水平 margin advance 无符号——负 margin 同效推进。
/// default-on；`ZW_INLINE_NEG_MARGIN=0` 回退旧 `> 0.0` 门（负 margin 静默丢弃）。
pub(super) fn inline_neg_margin_on() -> bool {
    static VALUE: LazyLock<bool> = LazyLock::new(|| default_on("ZW_INLINE_NEG_MARGIN"));
    selected(*VALUE, || default_on("ZW_INLINE_NEG_MARGIN"))
}

/// R5121（css-writing-modes-3 §2.4 bidi box model slice·phase 1）：段落级 UBA——
/// 控制符嵌入/覆盖作用域跨 run 边界 + level 边界 run 裂解 + 行级 L2 组序重排。
/// R5337 翻默认：行级 L2 精确化（`visual_levels` 完整 level 栈逐层反转）+ 全量
/// corpus A/B 零新红（bidi 控制符簇 16 案 1.04%–17.3% 收口面）。
/// `ZW_PARA_BIDI=0` 回退 per-run 校准路径（旧行为）。
pub(super) fn para_bidi() -> bool {
    static VALUE: LazyLock<bool> = LazyLock::new(|| default_on("ZW_PARA_BIDI"));
    selected(*VALUE, || default_on("ZW_PARA_BIDI"))
}

/// R5166（css-position-3 §static-position + css-text-3 line-breaking-019）：行内流 OOF
/// 元素发 `OofAnchor` 条目，断行层记录行内流静态位供 abspos 后处理锚定。default-on；
/// `ZW_OOF_INLINE_ANCHOR=0` 回退 collect 期静默跳过（旧行为：taffy block-flow cursor
/// 静态位）。
pub(super) fn oof_inline_anchor() -> bool {
    static VALUE: LazyLock<bool> = LazyLock::new(|| default_on("ZW_OOF_INLINE_ANCHOR"));
    selected(*VALUE, || default_on("ZW_OOF_INLINE_ANCHOR"))
}

/// s426（css-position-3 §4.1.1 × CSS2 §10.3.7「假想 position:static」）：display
/// 声明为 inline-level 的 abspos 经 §9.7 块化（float≠none / position absolute/fixed）
/// 后 computed display 已落块级，但假想盒（position:static 时 display 不块化）仍在
/// 行内流，静态位 = 行内光标位——collect OOF 臂按 `display_blockified_from_inline_level`
/// 补发锚（chromium positioned-grid-descendants 族 expected offsetX/offsetY 实证）。
/// default-on；`ZW_OOF_ANCHOR_DECLARED_INLINE=0` 回退 computed display 门（旧行为）。
pub(super) fn oof_anchor_declared_inline() -> bool {
    static VALUE: LazyLock<bool> = LazyLock::new(|| default_on("ZW_OOF_ANCHOR_DECLARED_INLINE"));
    selected(*VALUE, || default_on("ZW_OOF_ANCHOR_DECLARED_INLINE"))
}

/// R5415（css-inline-3 §5.2.2 OOF 不参与线盒高 / CSS2 §10.8.1 strut）：**OOF 锚空行**
/// （行盒唯一流内容是 OofAnchor + Br）br 空行 strut 取容器 used line-height
///（R5298 捕获）而非 20px legacy——OOF 锚零宽不占行高域，行高 = strut。
/// default-on；`ZW_OOF_ANCHOR_LINE_STRUT=0` 回退 20px。
pub(super) fn oof_anchor_line_strut() -> bool {
    static VALUE: LazyLock<bool> = LazyLock::new(|| default_on("ZW_OOF_ANCHOR_LINE_STRUT"));
    selected(*VALUE, || default_on("ZW_OOF_ANCHOR_LINE_STRUT"))
}

/// R5216（CSS2 §9.5 rule 8「shortened line box」）：原子盒 fit 门断行产生的**新空行**
/// 同样按 R4234 下绕 float——断行只保证原子盒离开前行 y 带，新行 y 带仍可能被 float
/// 缩到放不下（floats-wrap-top-below-inline-002l/r：行 2 带 50..100 被 float 左缘/
/// 右缘夹击 avail=0，span2 滞留前行右侧 (150,50)/(300,50) 与 float 重叠；chromium
/// 下绕到 float 底 y=150 行首 (0,150)）。default-on；
/// `ZW_ATOMIC_POSTBREAK_FLOAT_FIT=0` 回退仅入口空行下绕的旧行为。
pub(super) fn atomic_postbreak_float_fit() -> bool {
    static VALUE: LazyLock<bool> = LazyLock::new(|| default_on("ZW_ATOMIC_POSTBREAK_FLOAT_FIT"));
    selected(*VALUE, || default_on("ZW_ATOMIC_POSTBREAK_FLOAT_FIT"))
}

/// R5240（CSS2 §9.5 rule 8「shortened line box」）：行首**词**放不下 float 缩短后的
/// 剩余带宽（0 < avail < 词宽，R3785 只盖 avail≤0）时同 R4234 行首原子盒下绕——
/// 行位下移到最早结束的重叠 float 带底重算，直到放得下或不再与 float 重叠
///（floats-132：160px 词在 float 缩短的 140px 首行带强放溢出，满宽第二行本可容纳，
/// 上行溢出+下行红露）。default-on；`ZW_FIRST_WORD_FLOAT_FIT=0` 回退行首词原地强放。
pub(super) fn first_word_float_fit() -> bool {
    static VALUE: LazyLock<bool> = LazyLock::new(|| default_on("ZW_FIRST_WORD_FLOAT_FIT"));
    selected(*VALUE, || default_on("ZW_FIRST_WORD_FLOAT_FIT"))
}

/// R5316（CSS2 §10.8.1 va:text-* × 负 leading）：text-top/text-bottom 对齐参照 =
/// **父 content area**（字体度量、基线相对）——负 leading（line-height < A+D）时参照
/// 位越出行盒，half_leading 扩展下限被钳零、行盒不生长
///（vertical-align-negative-leading-001：chromium 行高 30/20/20，ZW 恒 10）。
/// 基线锚定需求与既有 half_leading 校准值取 max（正 leading 域零扰动）。
/// default-on；`ZW_VA_TEXT_BASELINE_PIN=0` 回退纯 half_leading 扩展（旧行为）。
pub(super) fn va_text_baseline_pin() -> bool {
    static VALUE: LazyLock<bool> = LazyLock::new(|| default_on("ZW_VA_TEXT_BASELINE_PIN"));
    selected(*VALUE, || default_on("ZW_VA_TEXT_BASELINE_PIN"))
}

/// R5317（CSS2 §10.3.2 replaced 元素行内参与 + §10.8.1 行盒围合）：img 原子级行内盒
/// 尺寸 = **border box**——行内 advance/行盒围合按 margin box（= ml + border box + mr）
/// 参与（chromium 同）。旧实现推 content box（CSS width/height），padding+border 不参与
/// advance/围合：c44-ln-box-001 img1 后文本 x−40（advance 丢 padding+border 40px）、
/// 行盒度量多 build 分裂（layout 树 border box 60 vs 存面/测量 CSS content 30 →
/// 行高 170 vs 110）。default-on；`ZW_IMG_ATOM_BORDER_BOX=0` 回退 content box 口径。
pub(super) fn img_atom_border_box() -> bool {
    static VALUE: LazyLock<bool> = LazyLock::new(|| default_on("ZW_IMG_ATOM_BORDER_BOX"));
    selected(*VALUE, || default_on("ZW_IMG_ATOM_BORDER_BOX"))
}

/// R5323（css-text-3 §4.1 phase-1 collapse 跨 inline 边界）：纯空白 run 的空格与
/// 上一内容词尾随空格同属一个空白序列时只保留前者 advance——R5297 词臂前导空格
/// 门（`!last_ended_collapsible_ws`）的对偶补全，本臂当时按「纯空白 run 路径不变」
/// 收窄未覆盖。`<span>X </span> <span>X </span>` 旧实现词间双计 2 空格
///（white-space-007 每行 4 X 共 3 行 vs chromium 折叠单空格 5 X 共 2 行）。
/// default-on；`ZW_WS_SEQ_PURE_RUN_COLLAPSE=0` 回退双 advance（旧行为）。
pub(super) fn ws_seq_pure_run_collapse() -> bool {
    static VALUE: LazyLock<bool> = LazyLock::new(|| default_on("ZW_WS_SEQ_PURE_RUN_COLLAPSE"));
    selected(*VALUE, || default_on("ZW_WS_SEQ_PURE_RUN_COLLAPSE"))
}

/// R5324（CSS2 §9.5 float 定位 + bugzilla 488725）：行中 float 锚遇到**由 nowrap
/// 内容溢出**的当前行（剩余带宽 < 0 ∧ 行片段 no_wrap）→ float 锚下移到本臂尾随
/// 推行后的下一行槽顶，不与该行共行（float-nowrap-1：290px nowrap 文本于 80px
/// 容器后接 float，旧锚 = 满溢行顶 → test ≡ notref 同像，mismatch 恒红）。
/// 非 nowrap 行溢出（stack-floats-003：advance 含既有空白折叠偏差，chromium 语义
/// remaining=0 共行）与剩余 ≥ 0 维持共行锚（floats-006）。
/// default-on；`ZW_FLOAT_LINE_OVERFLOW_DESCENT=0` 回退共行锚（旧行为）。
pub(super) fn float_line_overflow_descent() -> bool {
    static VALUE: LazyLock<bool> = LazyLock::new(|| default_on("ZW_FLOAT_LINE_OVERFLOW_DESCENT"));
    selected(*VALUE, || default_on("ZW_FLOAT_LINE_OVERFLOW_DESCENT"))
}

/// R5325（css-text-4 §text-wrap-balance）：`text-wrap: balance` 断点规划——纯文本段
/// 保持贪心行数、词间重排最小化行宽参差（min-Σw² DP）。算法 UA 自定义（spec 只约束
/// 「行数不增 + 均衡」），规划面 scope 门收窄到无浮动/无缩进/无原子与 bidi 的普通
/// white-space 段，其余维持贪心。default-on；`ZW_TEXT_WRAP_BALANCE=0` 回退纯贪心。
pub(super) fn text_wrap_balance() -> bool {
    static VALUE: LazyLock<bool> = LazyLock::new(|| default_on("ZW_TEXT_WRAP_BALANCE"));
    selected(*VALUE, || default_on("ZW_TEXT_WRAP_BALANCE"))
}

/// R5402（css-text-3 §letter-spacing「not applied at the start/end of a line」）：
/// 断行 fit 门赦免词尾字符的 letter-spacing——词在「不计其行尾 ls」时放得下则不折行
///（letter-spacing-200：「12三」于 5em 盒应恰一行，旧门把行尾 ls 计入行宽提前折行）。
/// 行内非末词 current_x 仍按全宽推进，行尾片段宽由 R4231 行末裁剪臂剪除，两臂语义闭环。
/// default-on；`ZW_LS_LINE_END_FIT=0` 回退旧行宽口径 fit 门。
pub(super) fn ls_line_end_fit() -> bool {
    static VALUE: LazyLock<bool> = LazyLock::new(|| default_on("ZW_LS_LINE_END_FIT"));
    selected(*VALUE, || default_on("ZW_LS_LINE_END_FIT"))
}

/// R5404（css-pseudo-4 #first-line-styling 切片 3a）：::first-line 伪样式 line-height
/// 位布局期应用——首行域（首个强制断前）文本 run 行高取伪样式解析值，与 ref 页
/// span 包裹变体的 run 同槽同值，行盒装配/strut 交互/glyph 垂直度量逐臂等价。
/// 驱动案 css-pseudo first-line-line-height-003（首行 lh 0 + span 版 ref 双块恒等）。
/// default-on；`ZW_FIRST_LINE_LH=0` 回退伪样式行高不消费（仅 color/bg 位，旧态）。
pub(super) fn first_line_lh() -> bool {
    static VALUE: LazyLock<bool> = LazyLock::new(|| default_on("ZW_FIRST_LINE_LH"));
    selected(*VALUE, || default_on("ZW_FIRST_LINE_LH"))
}

/// R5473（CSS2 §9.5 float 离流盒）：**行中** float 锚不产生换行——后继 inline 内容
/// 留原行续排（行内带消费机制已把前文推到 float 右侧带）。chromium oracle 定谳
///（floats-placement-vertical-001b 形 `<span>Hello<span float/></span>Kitty`：
/// "HelloKitty" 同行 x≈50 起，ZW 旧径 Kitty 掉行 1 为独有缺陷）。R3784 引入时
/// 「语义同 BlockBreak」为借推行机制的权宜，非 spec 决策。**行首锚**（空行）仍走
/// R3779b 臂（不推行 + current_x 带左缘重锚，003l 形 s1 落带右侧依赖该重锚）。
/// default-on；`ZW_FLOAT_ANCHOR_NO_BREAK=0` 回退锚推行旧行为。
pub(super) fn float_anchor_no_break() -> bool {
    static VALUE: LazyLock<bool> = LazyLock::new(|| default_on("ZW_FLOAT_ANCHOR_NO_BREAK"));
    selected(*VALUE, || default_on("ZW_FLOAT_ANCHOR_NO_BREAK"))
}

/// R5417（CSS2 §10.3.5 inline-block margin box 参排）：IFC 原子 fit 门占位 =
/// **margin box**（= ml + border box + mr，与同臂 placement advance 同口径）。
/// 旧径只计 border box：原子横 margin 越出行缘不折行、强留本行横向溢出
///（flexbox_first-line ref 页 li5：li4 margin-box 终点 714 + border box 191.2
/// = 905.2 ≤ 908 旧门「放得下」，margin box 969.2 > 908 应折——flex 侧 margin
/// box 参排正确折行，双页 4/4 vs 5/3 恒红）。default-on；
/// `ZW_ATOMIC_MARGIN_BOX_FIT=0` 回退 border box 口径。
pub(super) fn atomic_margin_box_fit() -> bool {
    static VALUE: LazyLock<bool> = LazyLock::new(|| default_on("ZW_ATOMIC_MARGIN_BOX_FIT"));
    selected(*VALUE, || default_on("ZW_ATOMIC_MARGIN_BOX_FIT"))
}

/// R5475（CSS2 §9.7 float 块化 = BFC 根，行盒归属其自身 IFC）：**单行 float 容器**
/// （is_floated 且 IFC 恰产 1 行）的 inline_layout 落盘放行——不要求 pure-Ahem /
/// float 排除带许可。floats-149 形归因（探针定谳）：`div.block > div[display:inline]
/// > span(文本, float:left 50%) + span(空, float:left)` 形中，文本行真 owner = 块化
/// float span 自身（chromium 同构：float 是 BFC 根，其文本行归属 float 内部 IFC）。
/// ZW 侧 span IFC 已正确产 1 行，旧 store 门因「非 pure-Ahem 且无 float 排除带」拒存
/// → 全树零行盒 → paint Path B 逐盒重跑兜住视觉，行盒消费面（滚动溢出行臂等）失据。
/// 多行 float 归 R5483 臂（下行 float_multiline_store）。
/// default-on；`ZW_FLOAT_OWN_LINE_STORE=0` 回退旧口径。
pub(super) fn float_own_line_store() -> bool {
    static VALUE: LazyLock<bool> = LazyLock::new(|| default_on("ZW_FLOAT_OWN_LINE_STORE"));
    selected(*VALUE, || default_on("ZW_FLOAT_OWN_LINE_STORE"))
}

/// R5483（行盒归属主案多行 float 切片）：**多行 float 容器**（is_floated 且 IFC 产
/// ≥2 行）inline_layout 落盘放行——R5475 单行放行的行数推广。R5483 探针定谳：
/// floats-149 形多行文本（8 词 float 宽 50% 折 4 行）span IFC 产 4 行、盒高 72 正确
/// （float extent 通道），但 store 门 R355 臂 `is_floated && lines > 1` 无条件拒存
/// → 行盒消费面失据与单行修复前同态；chromium oracle 单/多行同模型（float 行盒
/// 归属自身 IFC 不分行数）。R355 拒存域收窄为本开关关闭态回退（当年
/// multicol-fill-auto-001 float div 模拟列 ref 的 self-source 对称维护臂）。
/// default-on；`ZW_FLOAT_MULTILINE_STORE=0` 回退 R355 拒存口径。
pub(super) fn float_multiline_store() -> bool {
    static VALUE: LazyLock<bool> = LazyLock::new(|| default_on("ZW_FLOAT_MULTILINE_STORE"));
    selected(*VALUE, || default_on("ZW_FLOAT_MULTILINE_STORE"))
}

/// R5467 缺陷 2¹¹（CSS2 §8.3 margin box + css-writing-modes-4 行内轴映射）：竖排
/// IFC 原子子（InlineBlock 家族）行内轴（物理 Y）margin 三处断链——fragment y 漏
/// leading margin_top、fragment margin_top/bottom 字段硬编码 0.0（挂账 img-margin
/// 硬编码 0.0 原话）、extent 读 y+h 漏 trailing margin_bottom（深度游标 advance
/// 早已计 margin，堆叠第二子位置对而 extent 不对的自洽病理）。oracle chrome
/// img-margin 60×40 vs ZW 60×30。default-on；`ZW_ORTHO_FRAG_MARGIN=0` 回退
/// fragment 边缘/字段旧口径（深度游标 advance 不受本开关管辖）。
pub(super) fn orthog_frag_margin() -> bool {
    static VALUE: LazyLock<bool> = LazyLock::new(|| default_on("ZW_ORTHO_FRAG_MARGIN"));
    selected(*VALUE, || default_on("ZW_ORTHO_FRAG_MARGIN"))
}

#[cfg(test)]
mod tests {
    use super::select_value;

    #[test]
    fn snapshot_skips_live_lookup_and_fallback_uses_it() {
        let calls = std::cell::Cell::new(0);
        assert!(select_value(true, true, || {
            calls.set(calls.get() + 1);
            false
        }));
        assert_eq!(calls.get(), 0);

        assert!(!select_value(false, true, || {
            calls.set(calls.get() + 1);
            false
        }));
        assert_eq!(calls.get(), 1);
    }
}
