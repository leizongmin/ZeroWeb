//! CSS 级联算法。
//!
//! 实现级联优先级排序：按来源、!important、@layer、specificity、出现顺序
//! 决定每个属性的最终胜出声明。

use std::collections::HashMap;

use crate::{
    computed::{contains_env_function, contains_var_function},
    property::{ComputedStyle, PropertyRegistry, apply_property_value_with_quirks},
};
use zero_css_parser::values::{LengthValue, parse_length};

// k270 刀面指纹（revert 族 var() 替换产物级联重解释）：bin 内 grep -a 可验
//（DCE 课：const 未引用不物化，#[used] static 才落产物）。
#[used]
#[allow(dead_code)]
static K270_REVERT_FAMILY_FACE: [u8; 29] = *b"ZW-K270-REVERT-FAMILY-FACE-01";

// k271 刀面指纹（环边名字实参通道＋if() 环委托＋attr 材料名字实参收口＋
// 简写关键字支持面）：bin 内 grep -a 可验。
#[used]
#[allow(dead_code)]
static K271_CYCLE_CHANNEL_FACE: [u8; 28] = *b"ZW-K271-CYCLE-CHANNEL-FACE-1";

// k313 刀面指纹（column-count math 形级联早投门放行）：bin 内 grep -a 可验。
#[used]
#[allow(dead_code)]
static K313_CC_MATH_CASCADE_FACE: [u8; 28] = *b"ZW-K313-CC-MATH-CASCADE-FACE";

// k381 刀面指纹（revert 族保留键槽位孪生弃置）：bin 内 grep -a 可验。
#[used]
#[allow(dead_code)]
static K381_REVERT_SLOT_TWIN_FACE: [u8; 32] = *b"ZW-K381-REVERT-SLOT-TWIN-DROP-01";

/// CSS 声明来源。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Origin {
    /// 用户代理（浏览器默认样式表）。
    UserAgent = 0,
    /// 用户样式表。
    User = 1,
    /// 作者样式表。
    Author = 2,
}

/// 级联优先级键。
///
/// 编码了 CSS Cascading and Inheritance Level 5 的优先级规则。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CascadeOrder {
    /// 声明来源。
    pub origin: Origin,
    /// @layer 索引（None 表示未分层）。
    pub layer_index: Option<usize>,
    /// 选择器特异性 (A, B, C)。
    pub specificity: (u32, u32, u32),
    /// 源码出现顺序（越大越后出现）。
    pub position: usize,
    /// 是否为 !important 声明。
    pub important: bool,
    /// R4245（CSS Cascade 5「cascade contexts」）：style 属性是独立级联上下文——排序
    /// 在 unlayered 之上（内联声明胜任意选择器 sheet 声明），且 style 属性内 revert-layer
    /// 的回退「上一上下文」= author origin（driving: revert-layer-009/012）。sheet 声明
    /// 恒 false（普通路径排序零变化）。
    pub style_attribute: bool,
    /// 45 号 M1（CSS Scoping §5，https://drafts.csswg.org/css-scoping/#cascading）：
    /// 树上下文——0 = 外层树（文档表），1 = 更深嵌套树（shadow 宿主段）。normal 声明
    /// 外层胜、!important 内层胜（sort_key 按 important 反转该轴）。既有声明恒 0
    ///（同值比较落入后轴，非 shadow 页排序逐位不变）。
    pub tree_context: u8,
    /// k131 Face C（css-shadow-1 §css-tree-scoped-name，
    /// https://drafts.csswg.org/css-shadow-1/#css-tree-scoped-reference）：声明 origin
    /// 树作用域根——None = 文档作用域（light 页常态）；Some(root) = 声明来自该 shadow
    /// 根的树表（主匹配＝元素自身作用域、宿主段＝元素自身根、slotted 段＝slot 所属树
    /// 根）。排序不消费该轴（非 sort_key 分量）；胜者旁表随身带出，供 4.755
    /// `<dashed-function>` 替换站按声明作用域链查函数注册表（内层屏蔽外层、链尾落
    /// 文档表）。
    pub scope_root: Option<zero_dom::NodeId>,
    /// k272（css-cascade-5 §7.3.6 `revert-rule` 按**样式规则**回滚——
    /// https://drafts.csswg.org/css-cascade-5/#revert-rule-keyword）：声明所属样式规则
    /// 标识（matcher `push_style_rule_decls` 入口快照；同一次出栈的声明同值）。
    /// `revert-rule` 重选排除同值组的全部声明（规则视同不存在）；排序不消费该轴。
    /// UA 段/表现提示/内联段为段内合成值（段间加偏移防跨段同值误组）。
    pub rule_seq: u32,
}

impl CascadeOrder {
    /// 创建一个新的级联顺序。
    pub fn new(
        origin: Origin,
        layer_index: Option<usize>,
        specificity: (u32, u32, u32),
        position: usize,
        important: bool,
    ) -> Self {
        Self {
            origin,
            layer_index,
            specificity,
            position,
            important,
            style_attribute: false,
            tree_context: 0,
            scope_root: None,
            rule_seq: 0,
        }
    }

    /// 计算 Ord 比较用的排序键。
    ///
    /// 返回一个元组，按照级联优先级从低到高排列：
    /// 1. normal < important
    /// 2. important 时: user-agent > user > author（反转）
    ///    normal 时: author > user > user-agent
    /// 3. 树上下文：normal 外层树 > 内层树；important 内层树 > 外层树（CSS Scoping §5）
    /// 4. style 属性 > sheet 声明（独立级联上下文，R4245，不分 importance 恒最高）
    /// 5. unlayered > layered；important 反转：layered > unlayered（cascade-5 §6.4）
    /// 6. later layer > earlier layer；important 反转：earlier > later（cascade-5 §6.4）
    /// 7. higher specificity wins
    /// 8. later position wins
    fn sort_key(&self) -> (bool, u8, u8, bool, bool, usize, (u32, u32, u32), usize) {
        // 计算 origin 排序值
        // normal: author(2) > user(1) > ua(0)
        // important: ua(0) > user(1) > author(2) -- 注意反转
        let origin_priority = if self.important {
            // important 时：ua 最高
            match self.origin {
                Origin::UserAgent => 2,
                Origin::User => 1,
                Origin::Author => 0,
            }
        } else {
            // normal 时：author 最高
            match self.origin {
                Origin::Author => 2,
                Origin::User => 1,
                Origin::UserAgent => 0,
            }
        };

        // 树上下文排序值（CSS Scoping §5）：normal 外层(0) 胜内层(1) → 外层取 1；
        // important 反转 → 内层取 1。既有声明 tree_context 恒 0 → normal 恒 1、
        // important 恒 0，两两比较同值落入后轴（非 shadow 页零变化）。
        let tree_ctx_priority = if self.important {
            self.tree_context
        } else {
            1 - self.tree_context
        };

        // 层轴（CSS Cascade 5 §6.4）：normal 分区 unlayered (None) > layered (Some)、
        // later layer > earlier layer；important 分区反转——layered > unlayered、
        // earlier layer > later layer。R4245 已在 slow path（cascade_slow_key）采用该
        // 语义；45 号 M3 layer-slotted-rule 证明主路径同样需要（unlayered red!important
        // 不当压过 layered green!important）。style 属性轴（下一轴）恒最高，不参与反转。
        let is_unlayered = if self.important {
            self.layer_index.is_some()
        } else {
            self.layer_index.is_none()
        };
        let layer_idx = match self.layer_index {
            None => 0,
            // unlayered 轴已由 is_unlayered 分离；此值仅在 layered 同侧比较中生效，
            // important 时取 MAX-i 使早层胜晚层。
            Some(i) if self.important => usize::MAX - i,
            Some(i) => i,
        };

        (
            self.important,       // 1. important > normal
            origin_priority,      // 2. 来源优先级
            tree_ctx_priority,    // 3. 树上下文（CSS Scoping §5，45 号 M1）
            self.style_attribute, // 4. style 属性上下文 > sheet（R4245）
            is_unlayered,         // 5. unlayered > layered
            layer_idx,            // 6. later layer > earlier
            self.specificity,     // 7. higher specificity
            self.position,        // 8. later position
        )
    }
}

impl PartialOrd for CascadeOrder {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl std::cmp::Ord for CascadeOrder {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.sort_key().cmp(&other.sort_key())
    }
}

/// 样式声明（带级联信息）。
///
/// property/value 借用输入声明（计算样式热路径：每元素每属性省 2 次 String 分配，
/// 见 `cascade` 注释）。生命周期与来源声明（stylesheet AST / 展开列表）绑定。
#[derive(Debug, Clone)]
pub struct CascadedDeclaration<'a> {
    /// 属性名。
    pub property: &'a str,
    /// 属性值（原始字符串）。
    pub value: &'a str,
    /// 级联顺序。
    pub order: CascadeOrder,
}

/// 不允许负长度值的盒模型尺寸属性。
///
/// CSS 2.1 §8.3/§8.4（padding）、§10.2/§10.5（width/height）、§10.4（min-/max-）
/// 以及 §8.5.1（border-width）规定这些属性的负长度值非法，整条声明按未声明处理。
/// 与 `apply.rs` 的 border-*-width 负值拒绝同源；此处补全 width/height/min-/max-/padding，
/// 并在级联阶段处理——apply 阶段太晚（cascade 已丢弃较低优先级的合法回退声明，
/// 见 R512 numbers-units-006 机制分析）。
const NEGATIVE_ILLEGAL_PROPS: &[&str] = &[
    "width",
    "height",
    "inline-size",
    "block-size",
    "min-width",
    "min-height",
    "max-width",
    "max-height",
    "padding-top",
    "padding-right",
    "padding-bottom",
    "padding-left",
    "border-top-width",
    "border-right-width",
    "border-bottom-width",
    "border-left-width",
];

/// 判定一条声明是否为「盒模型尺寸属性的负长度」（级联时应按未声明处理）。
///
/// 覆盖所有可解析为负值的长度单位：px（含 cm/in/mm/pt/pc/Q 等解析时转 px 的绝对单位）、
/// em/rem/ch、%。calc() 负值需另行求值，此处不涉及。非盒模型尺寸属性恒返回 false。
fn is_invalid_negative_length(property: &str, value: &str) -> bool {
    if !NEGATIVE_ILLEGAL_PROPS.contains(&property) {
        return false;
    }
    // css-variables-1 §3：含 var()/env() 的 pending-substitution 值（含简写
    // 哨兵形）级联期合法性不可判定——替换在 computed-value time，产物非法走
    // IACVT 而非级联丢弃。提前放行待 compute 裁决（k270 revert-in-fallback：
    // `margin: var(--unknown, revert)` 长手须能成为级联胜者）。
    // <https://drafts.csswg.org/css-variables-1/#substitute-a-var>
    if value.starts_with(crate::shorthand::ZWSP_SENTINEL_PREFIX)
        || contains_var_function(value)
        || contains_env_function(value)
    {
        return false;
    }
    match parse_length(value) {
        Some(LengthValue::Px(p)) if p < 0.0 => true,
        Some(LengthValue::Em(e)) if e < 0.0 => true,
        Some(LengthValue::Rem(r)) if r < 0.0 => true,
        Some(LengthValue::Cap(c)) if c < 0.0 => true,
        Some(LengthValue::Rcap(c)) if c < 0.0 => true,
        Some(LengthValue::Ch(c)) if c < 0.0 => true,
        Some(LengthValue::Ic(i)) if i < 0.0 => true,
        Some(LengthValue::Ric(i)) if i < 0.0 => true,
        Some(LengthValue::Percentage(p)) if p < 0.0 => true,
        _ => false,
    }
}

/// 「有限关键字值」属性：值空间为固定关键词集合，`parse_X` 返回 `None` 即确定非法
/// （CSS 规范：值无法解析时整条声明作为解析错误丢弃）。
///
/// 这些属性的 `parse_X` 函数是权威整串匹配，且与 `apply.rs` 调用的是**同一个**函数
/// （均经 `zero_css_parser::values::parse_X`，定义于 `values/color.rs`）——故
/// `parse_X` 接受的值 `apply` 必能消费，`parse_X` 拒绝的 `apply` 必拒绝，零
/// false-positive。长度/颜色/简写属性值空间开放，不在此列。
const ENUM_KEYWORD_PROPS: &[&str] = &[
    "display",
    "position",
    "float",
    "clear",
    "overflow",
    "overflow-x",
    "overflow-y",
    "visibility",
    "box-sizing",
    "flex-direction",
    "flex-wrap",
    "flex-line-count",
    "column-count",
];

/// 判定一条声明是否为「有限关键字值属性的非法值」（级联时应按未声明处理）。
///
/// 与 `is_invalid_negative_length` 同理：在 apply 阶段拒绝太晚——cascade 已丢弃较低
/// 优先级的合法回退声明。例 `display: flex inline-flex`（无效双值）应回退到 UA 默认
/// `block`（保留已级联值），而非重置为初值 `inline`（CSS error-handling：非法声明
/// 忽略）。驱动案 css-flexbox/flexbox_display（19.99% diff）。无合法回退时属性不进入
/// 级联结果→初值/继承，与旧行为一致。
fn is_invalid_enum_value(property: &str, value: &str) -> bool {
    use zero_css_parser::values::{
        parse_box_sizing, parse_clear, parse_column_count, parse_display, parse_flex_direction, parse_flex_line_count,
        parse_flex_wrap, parse_float, parse_overflow, parse_position, parse_visibility,
    };
    if !ENUM_KEYWORD_PROPS.contains(&property) {
        return false;
    }
    // css-variables-1 §3：含 var()/env() 的 pending-substitution 值（含简写
    // 哨兵形）级联期合法性不可判定——`display: var(--unknown, revert)` 在
    // parse_display 恒拒被误丢、低优先级声明冒胜（k270 revert-in-fallback
    // display 键 got grid 实证）。提前放行待 compute 裁决（产物非法走 IACVT）。
    // <https://drafts.csswg.org/css-variables-1/#substitute-a-var>
    if value.starts_with(crate::shorthand::ZWSP_SENTINEL_PREFIX)
        || contains_var_function(value)
        || contains_env_function(value)
    {
        return false;
    }
    let v = value.trim();
    match property {
        "display" => parse_display(v).is_none(),
        "position" => parse_position(v).is_none(),
        "float" => parse_float(v).is_none(),
        "clear" => parse_clear(v).is_none(),
        "overflow" | "overflow-x" | "overflow-y" => parse_overflow(v).is_none(),
        "visibility" => parse_visibility(v).is_none(),
        "box-sizing" => parse_box_sizing(v).is_none(),
        "flex-direction" => parse_flex_direction(v).is_none(),
        "flex-wrap" => parse_flex_wrap(v).is_none(),
        // k38414（css-flexbox-2 §6.1）：flex-line-count 须为 ≥1 整数，非法值级联期
        // 丢弃（同 R2066 column-count 口径：防后到非法声明覆盖前到合法值）。
        "flex-line-count" => parse_flex_line_count(v).is_none(),
        // R2066：column-count 须为 auto 或正整数（CSS Multicol §3）。
        // 非法值（-1 / 2.1 等）须在级联时按未声明处理——否则后到的非法声明因 order 更高
        // 胜出，apply 阶段 parse_column_count 返 None 不赋值，column_count 回退初值 Auto，
        // 覆盖前到的合法值（multicol-count-negative/non-integer：column-count:4 后跟 -1/2.1）。
        // k313：math 函数形不得按纯 u32 文法判死——顶层 math function 可用于
        // <integer [1,∞]> 文法位（css-values-4 §10.5），progress-computed
        // column-count 链 `calc(progress(...) * 4)` 曾被本门整条级联误丢（同树
        // order 链过、probe6 D4 calc(2*3) 同死实证误投在早投层非 apply 臂）。
        // math 形提前放行待 apply 裁决：求值失败/值域外不生效（引擎 apply 失败
        // 路径保持既有字段值——越域 math 形不落值，钉测 calc(-1) 前值幸存实证）；
        // 字面非法维持 parse-drop（R2066 前值幸存同果）。spec 严格 IACVT 语义
        // （前值不复活）属全引擎 apply 失败路径同族偏差，非本刀范围。
        // https://drafts.csswg.org/css-values-4/#calc-type-checking
        "column-count" => parse_column_count(v).is_none() && zero_css_parser::values::parse_math_function(v).is_none(),
        _ => false,
    }
}

/// 将遗留属性名别名规范化为标准名。
///
/// CSS 规范中部分属性有遗留别名，指向同一属性（同一 computed 字段、同一级联槽位）。
/// 必须在级联分组前规范化，否则别名名与标准名会成为**两个不同的级联键**——
/// 别名声明的值会被后续「该属性未出现在级联表」的继承逻辑用父值/初始值覆盖。
///
/// 当前映射（CSS Text 3 §5.3）：
/// - `word-wrap` → `overflow-wrap`（遗留别名，二者完全等价）
pub(crate) fn canonical_property_name(property: &str) -> &str {
    match property {
        "word-wrap" => "overflow-wrap",
        // css-fonts-4 §font-width-prop：font-width 为 font-stretch 的**新名**（同一属性、
        // 同一 computed 值），font-stretch 为 legacy alias——ZW 存储槽 `style.font_stretch`
        // 单字段。不 canonical 化前两名声明各占独立级联槽位写同一字段（终值 HashMap
        // 迭代序硬币翻转），且 font-width 单独声明时主循环 apply 后继承填充循环发现
        // `font-stretch` 槽「未声明」→ 父值覆盖（font-width-computed 全腿回初始值实证）。
        // canonical 化后同槽位按 CascadeOrder（position）竞争，后声明胜。font-width
        // 与 word-wrap 的差异：font-width 仍注册进 PropertyRegistry（decl_supported
        // 尾门 `known_properties().contains` 驱动 CSS.supports/valid 语料，注销即全
        // 拒），因此继承填充循环需显式跳过 canonical 别名（inheritance.rs 以本函数
        // 比对）；直接 apply/validate/serialize 通道按原名接受（apply_advanced 双名
        // 臂、validate 白名单、gCS 序列化臂）。
        // https://drafts.csswg.org/css-fonts-4/#font-width-prop
        "font-width" => "font-stretch",
        // CSS Logical Properties（sizing 族）：R5128 起不再在此 canonical 化——canonical
        // 化把映射钉死在 horizontal-tb（block-size→height），垂直书写模式经 converter 轴
        // 交换后落在行内轴（block-size 在 vertical-lr 应为物理宽，实证渲染为物理高 →
        // css-writing-modes 族 block-size 案全隐）。改走 R4448/R4449 延迟臂：级联保持
        // logical 名独立槽位（与 physical 声明按 specificity/order 竞争，css-logical
        // cascading-001 语义不变），继承完成后按元素最终 writing-mode 映射物理槽位应用
        //（logical_alias_physical_slot + is_logical_property_name size 族分支）。
        // kill-switch ZW_LOGICAL_SIZE=0 回落旧 canonical 化（horizontal-tb 语义）。
        // driving: css/css-multicol/multicol-span-all-rule-002（vertical-lr section 子元素
        // block-size 全隐）。
        "inline-size" | "block-size" | "min-inline-size" | "min-block-size" | "max-inline-size" | "max-block-size"
            if !logical_size_deferred_enabled() =>
        {
            match property {
                "inline-size" => "width",
                "block-size" => "height",
                "min-inline-size" => "min-width",
                "min-block-size" => "min-height",
                "max-inline-size" => "max-width",
                _ => "max-height",
            }
        }
        // R2919：vendor 前缀 longhand 别名 canonical 化（legacy static web 兼容，DC-13 Tier 1）。
        // 2010s 老式静态页面大量用 `-webkit-` 前缀属性；parser 容忍 vendor 前缀（不丢弃声明），
        // 但未规范化前这些声明在 apply 阶段无匹配槽位 → 静默 no-op。此处把**值语法与标准
        // 完全一致、且标准 longhand 已全实现（apply+registry+inherit）的 1:1 别名**规范化为
        // 标准名，使其经 cascade 正常应用。仅显式列出经验证安全的别名——不通用 strip 前缀，
        // 因部分 `-webkit-` 属性值语法/语义与标准不同（如 `-webkit-background-clip` 历史接受
        // 无 `-box` 后缀的 `padding`/`border`，标准要求 `padding-box`），通用映射会致值解析
        // 失败。每个别名与标准名同槽位竞争（同优先级后者胜），与真实浏览器行为一致。
        "-webkit-user-select" => "user-select",
        "-webkit-appearance" => "appearance",
        "-webkit-box-shadow" => "box-shadow",
        "-webkit-background-size" => "background-size",
        // k108 刀池 alias 刀（css-animations-1 legacy alias）：-webkit-animation-delay
        // 为 animation-delay 别名——级联同槽位，且 random() 种子键取 canonical 名
        //（css-values-5 §random：别名属性共享 unprefixed 名作缓存键，别名形与
        // 标准形计算值恒等）。
        // https://drafts.csswg.org/css-animations-1/#animation-delay
        "-webkit-animation-delay" => "animation-delay",
        // R2920：3D Transforms 簇 vendor 前缀 longhand 别名（值语法与标准完全一致；transform/
        // origin/perspective/backface/transform-style 均为 longhand，无 shorthand 展开路径，故
        // cascade canonical 点即可；不依赖外部资源故无 broken-image 风险）。早期移动端优化页
        // 常仅用 `-webkit-transform` 无 unprefixed 回退，此处使其生效。
        "-webkit-transform" => "transform",
        "-webkit-transform-origin" => "transform-origin",
        "-webkit-transform-style" => "transform-style",
        "-webkit-backface-visibility" => "backface-visibility",
        "-webkit-perspective" => "perspective",
        "-webkit-perspective-origin" => "perspective-origin",
        // R2921：`-webkit-line-clamp` → `line-clamp`（web-compat 遗留别名，值语法与标准
        // 完全一致——apply_advanced 已按别名处理，但未 canonical 化前与 `line-clamp` 各占
        // 独立槽位 → 同规则内两个声明双写 style.line_clamp，终值由 HashMap 迭代序（进程
        // 随机种子）决定 → line-clamp-019 结果进程级硬币翻转（64px/128px）。canonical 化后
        // 同槽位按 CascadeOrder（position）竞争，后声明胜，与真实浏览器一致。
        // driving: css-overflow/line-clamp/line-clamp-019。
        // R3771：`-webkit-line-clamp` 移出通用 canonical 化——css-overflow-3 规定 legacy
        // 别名仅在 `display: -webkit-box / -webkit-inline-box` 上下文生效（webkit-line-clamp-001：
        // 无 -webkit-box 声明 → 整条 no-op，ref 为不 clamp 全内容）；且生效时 clamp 只作用于
        // 容器自身 IFC（webkit-line-clamp-008 assert：「Lines in IFC are skipped」的独立 FC 子
        // 行不计数语义 = ZW 跨块 pass 须跳过，由 `line_clamp_legacy_webkit` 标记驱动）。
        // 通用 canonical 化丢失「声明来自 prefixed 别名」的溯源 → 标记永不置位 + 无 -webkit-box
        // 时误 clamp（001 系 10.46%）。现改在 `cascade()` 内做**带溯源的门控合并**：
        // ① 元素级联中存在 `display: -webkit-box/-webkit-inline-box` 声明（legacy 上下文）时，
        //   prefixed 声明与标准 `line-clamp` 同槽位按 CascadeOrder 竞争（保留 R2921 确定性）；
        // ② 竞争胜出者若为 prefixed：legacy 上下文 → 应用值 + 置合成键
        //   `-webkit-line-clamp-origin`（inheritance 据此置 `line_clamp_legacy_webkit`）；
        //   非 legacy 上下文 → 整条 no-op（连败者的标准声明也不回退，034 assert：
        //   prefixed 胜出但不适用 = clamp 完全不生效）。
        //   胜出者为标准 `line-clamp` → 照常应用、无标记（text-overflow-string-001：box 声明
        //   不影响标准属性的适用性）。
        _ => property,
    }
}

/// R3771：值是否为 legacy `-webkit-box` / `-webkit-inline-box` display 声明。
/// 解析器无对应 DisplayValue（声明被丢，used display 回退 block），此处只做
/// 「声明存在性」检测供 `-webkit-line-clamp` 适用性门控（css-overflow-3 legacy 语义）。
fn is_legacy_webkit_box_value(value: &str) -> bool {
    let v = value.trim();
    v.eq_ignore_ascii_case("-webkit-box") || v.eq_ignore_ascii_case("-webkit-inline-box")
}

/// R5128：logical sizing 族（inline-size/block-size 及 min/max 变体）延迟臂开关。
///
/// 开启（`ZW_LOGICAL_SIZE=1`）时级联不 canonical 化这六个属性名——保持独立槽位，
/// 由继承完成后的 R4448/R4449 延迟臂按元素最终 writing-mode 映射物理槽位
/// （css-logical-1 §2 + css-writing-modes-3 §7.1 轴语义）。
///
/// 默认关闭：回落 horizontal-tb canonical 化旧路径（css-writing-modes-3 §7.3
/// 正交流中的物理轴行为）。原因是正交根本地机制（vertical_block_flow 正交填充、
/// abspos 尺寸解析、table/replaced intrinsic）按 htb 槽位约定读取 cs.width/height，
/// 纯 own-wm 映射会致 css/css-sizing/div-*-orthogonal-* 族（13 案）复红；
/// 而旧映射又使 css-grid/firefox-bug-1881495 等 grid/multicol/table 垂直上下文
/// 案例无法修复。待正交根本地机制支持 own-wm 尺寸读取后再默认开启。
pub(crate) fn logical_size_deferred_enabled() -> bool {
    static ENABLED: std::sync::LazyLock<bool> =
        std::sync::LazyLock::new(|| std::env::var("ZW_LOGICAL_SIZE").as_deref() == Ok("1"));
    *ENABLED
}

/// 级联算法。
///
/// 接收一组级联声明，按属性名分组后，为每个属性选择优先级最高的声明。
///
/// # 返回值
///
/// 返回一个 HashMap，键为属性名，值为胜出的声明值。
// https://drafts.csswg.org/css-cascade-4/#cascading
/// 级联算法（R4449：同时返回各属性胜者的 CascadeOrder 旁表——供 compute 逻辑/物理
/// 别名消解（css-cascade overlapping aliases）：逻辑属性按元素最终 writing-mode 映射
/// 物理槽位，与该槽位物理别名胜者按级联序择一。k159：另返回 custom property
/// revert-* 产物回退目标旁表（css-mixins-1 result descriptor 域；
/// csswg-drafts#10443）——复用既有 [`compute_custom_kw_fallbacks`] 预置函数，
/// 见 [`CustomKwFallback`]）。
pub fn cascade_with_orders<'a>(
    declarations: Vec<CascadedDeclaration<'a>>,
    quirks: bool,
) -> (
    HashMap<String, String>,
    HashMap<String, CascadeOrder>,
    HashMap<String, CustomKwFallback>,
    HashMap<String, Vec<KwSubstDecl>>,
    // k319：UA 段回退旁表（键名/值文本借声明 'a 原文，order 克隆）——owned 化由
    // 调用方（lib.rs CascadeOutcome 构造）在 author revert 胜者存在时执行。
    Option<Vec<(&'a str, &'a str, CascadeOrder)>>,
    // k319：revert 截止胜者旁表（键＝revert 截止产生的属性，值＝触发 revert 的
    // author 声明 order）——消解面槽位级撤除豁免判定数据源。
    HashMap<String, CascadeOrder>,
) {
    cascade_impl(declarations, quirks)
}

/// 兼容入口（不消费 order 旁表的既有调用/测试）。
pub fn cascade<'a>(declarations: Vec<CascadedDeclaration<'a>>, quirks: bool) -> HashMap<String, String> {
    cascade_impl(declarations, quirks).0
}

fn cascade_impl<'a>(
    declarations: Vec<CascadedDeclaration<'a>>,
    quirks: bool,
) -> (
    HashMap<String, String>,
    HashMap<String, CascadeOrder>,
    HashMap<String, CustomKwFallback>,
    HashMap<String, Vec<KwSubstDecl>>,
    Option<Vec<(&'a str, &'a str, CascadeOrder)>>,
    HashMap<String, CascadeOrder>,
) {
    // k159：revert-* 产物回退目标旁表（--* 多声明组预置两轴次优，消费臂
    // 不读表零误伤——见 compute_custom_kw_fallbacks）。须在 declarations 被
    // 分组 move 前调用。
    let custom_revert_fallbacks = compute_custom_kw_fallbacks(&declarations);
    // k319（R5993）：UA 段声明借收集（分组 move 前取 refs，零分配）——author origin
    // 裸 `revert` 胜者的来源回退旁表原料。css-cascade-4 #default：author revert 回退
    // 到 user origin（无 user sheet）→ UA origin **重新级联**取值；槽位归属依赖元素
    // 最终 writing-mode（UA h1 `margin-block-start` 与 author 物理 `margin-top: revert`
    // 同槽），cascade 面无 wm 不可判——旁表携带 UA 段全量声明（键名+值文本+order），
    // 由 inheritance 消费臂按最终 wm 逐条映射物理槽过滤。仅 author revert 胜者页构建
    //（尾段判定），其余页 None 零成本。
    let ua_segment_refs: Vec<(&'a str, &'a str, CascadeOrder)> = declarations
        .iter()
        .filter(|d| d.order.origin == Origin::UserAgent)
        .map(|d| (d.property, d.value, d.order.clone()))
        .collect();
    // R3771/R3773：`-webkit-line-clamp` 适用性门控（css-overflow-3：仅 display:-webkit-box
    // / -webkit-inline-box **且 -webkit-box-orient:vertical** 上下文生效——webkit-002：缺
    // orient 声明按默认 horizontal → clamp 不适用（ref 为不 clamp 全 5 行）；webkit-015：
    // 显式 horizontal → 同样不适用）。元素级联中存在两条声明即视为 legacy 上下文（两个
    // 属性均被解析器丢弃、apply 阶段不可见，只能提前在声明层检测）。
    let has_legacy_webkit_box = declarations
        .iter()
        .any(|d| d.property.eq_ignore_ascii_case("display") && is_legacy_webkit_box_value(d.value))
        && declarations.iter().any(|d| {
            d.property.eq_ignore_ascii_case("-webkit-box-orient") && d.value.trim().eq_ignore_ascii_case("vertical")
        });
    // R3798：legacy `-webkit-box` **水平语义**上下文——display:-webkit-box/-webkit-inline-box
    // 存在但无 `-webkit-box-orient: vertical`（webkit-line-clamp-046：clamp 不适用，-webkit-box
    // 保持 flex 式行为——chromium ref 用 display:flex + justify-content:center 表达期望）。
    // 门控收窄：仅当元素同时声明 `-webkit-box-pack`/`-webkit-box-align`（flex 布局意图）
    // 才映射 flex——002（box + clamp、无 pack/align）ref 为**普通块**（5 行不收缩），映射
    // flex 会误单行化（-1 回归实证）。
    let has_legacy_box_horizontal = declarations
        .iter()
        .any(|d| d.property.eq_ignore_ascii_case("display") && is_legacy_webkit_box_value(d.value))
        && !declarations.iter().any(|d| {
            d.property.eq_ignore_ascii_case("-webkit-box-orient") && d.value.trim().eq_ignore_ascii_case("vertical")
        })
        && declarations.iter().any(|d| {
            d.property.eq_ignore_ascii_case("-webkit-box-pack") || d.property.eq_ignore_ascii_case("-webkit-box-align")
        });
    // 按属性名分组（遗留别名先规范化为标准名——见 canonical_property_name）。
    // by_property 键借用声明自身的 property（&'a str，不克隆）——热路径每属性省 1 次
    // String 分配；分组内声明也是借用（构造侧已省克隆，见 collect_declarations）。
    let mut by_property: HashMap<&'a str, Vec<CascadedDeclaration<'a>>> = HashMap::new();
    // R4184：非 legacy 上下文被丢弃的 `-webkit-line-clamp` 声明中最高 CascadeOrder
    //（供下方与标准 `line-clamp` 槽位的级联竞争判定）。
    let mut dropped_prefixed_best: Option<CascadeOrder> = None;
    // R5401：水平 legacy `-webkit-box` display 映射虚拟声明的 order 集（供胜者溯源）。
    let mut mapped_legacy_display_orders: Vec<CascadeOrder> = Vec::new();
    for decl in declarations {
        // k117（css-mixins-1 §apply-rule）：`@apply` 原文条目（css-parser CSSOM
        // cssText 读回门载体——`@apply --m1;` 序列化保留形）非样式声明，级联跳过
        //（展开语义在 parse 期完成；属性名 `@` 起头不与真实 CSS 属性冲突）。
        if decl.property.starts_with('@') {
            continue;
        }
        // `all` 简写（CSS Cascading 4 §3.1 / CSS All 1）：值必须是 CSS-wide 关键字
        // （initial/inherit/unset/revert/revert-layer）。展开为对所有已知 longhand 属性的
        // 虚拟声明（**同一 order**），让既有 per-property max-by-order 级联自然解析
        // longhand-vs-`all` 优先级——同规则内 longhand 后于 `all` 声明则胜，先于则被 `all` 覆盖；
        // 高特异性规则的 `all` 胜过低特异性规则的 longhand。排除 `direction`/`unicode-bidi`
        // （CSS All 1 §3：`all` 不重置这两者）；自定义属性 `--*` 不在 known_properties，天然不受影响。
        // 未实现前 `all` 在此处被 apply 无识别当非法丢，从未生效。driving: css-cascade all-prop-*。
        // kill-switch `ZW_ALL_SHORTHAND=0`（default-on）关闭则退化为「`all` 不展开 = 旧无效果」。
        if decl.property.eq_ignore_ascii_case("all")
            && is_css_wide_keyword(decl.value)
            && crate::env_cache::default_on("ZW_ALL_SHORTHAND")
        {
            let order = decl.order.clone();
            for prop in PropertyRegistry::known_properties() {
                if matches!(*prop, "direction" | "unicode-bidi") {
                    continue;
                }
                by_property.entry(*prop).or_default().push(CascadedDeclaration {
                    property: prop,
                    value: decl.value,
                    order: order.clone(),
                });
            }
            continue;
        }
        // 逻辑尺寸延迟臂（默认关闭全局延迟时仅放开 block-size 全值 + inline-size
        // 百分比）：垂直书写上下文的 block-size 在旧 canonical 化下错落 height 槽
        // （scroll(y) inline-content block-size:5px/height 与 inline-size:100% 同槽
        // 竞争）；继承延迟臂再按父级定尺寸门决定是否按交换帧定轴，正交根 fit-content
        // 仍走旧 htb 槽约定，避免 css-sizing orthogonal 回归。
        let logical_size_candidate = matches!(decl.property, "block-size" | "inline-size")
            && (decl.property == "block-size" || decl.value.contains('%'));
        let canonical = if logical_size_candidate {
            decl.property
        } else {
            canonical_property_name(decl.property)
        };
        // R3798：legacy `-webkit-box` **水平语义**映射（无 vertical orient 上下文）——
        // ① display 声明改写为真实 flex 值（-webkit-box→flex、-webkit-inline-box→inline-flex）
        //   作同 order 虚拟声明（同槽更高优先级作者显式 display 照常胜出，R3791 同款）；
        // ② `-webkit-box-pack:<v>` → `justify-content:<v>`、`-webkit-box-align:<v>` →
        //   `align-items:<v>`（值语法 046 用 center 与现代值一致；046 ref 即 flex + center）。
        // 有子盒普通 display 声明时不覆盖（级联决定）。仅水平语义上下文（vertical 走 R3791 块化）。
        if has_legacy_box_horizontal {
            if decl.property.eq_ignore_ascii_case("display") && is_legacy_webkit_box_value(decl.value) {
                let mapped = if decl.value.trim().eq_ignore_ascii_case("-webkit-inline-box") {
                    "inline-flex"
                } else {
                    "flex"
                };
                // R5401：记录映射虚拟声明的 order，供胜者溯源——仅当**映射值胜出**时才置
                // legacy 标记（作者显式 display:flex 胜出 → 元素是真 flex，align-self 照常适用）。
                mapped_legacy_display_orders.push(decl.order.clone());
                by_property.entry(canonical).or_default().push(CascadedDeclaration {
                    property: decl.property,
                    value: mapped,
                    order: decl.order,
                });
                continue;
            }
            if decl.property.eq_ignore_ascii_case("-webkit-box-pack") {
                by_property
                    .entry("justify-content")
                    .or_default()
                    .push(CascadedDeclaration {
                        property: "justify-content",
                        value: decl.value,
                        order: decl.order,
                    });
                continue;
            }
            if decl.property.eq_ignore_ascii_case("-webkit-box-align") {
                by_property.entry("align-items").or_default().push(CascadedDeclaration {
                    property: "align-items",
                    value: decl.value,
                    order: decl.order,
                });
                continue;
            }
        }
        // R3771：`-webkit-line-clamp` 走门控分组——非 legacy 上下文整条丢弃（no-op）；
        // legacy 上下文保留原名（不 canonical 化，与标准 `line-clamp` 分槽入组，由下方
        // 合并步骤按 CascadeOrder 确定性决出唯一胜者）。CSS-wide 关键字值交由通用
        // 胜者选择逻辑处理（inherit 等对 prefixed 别名同样合法）。
        // R4184（css-overflow-4 #line-clamp + css-overflow-3）：非 legacy 上下文丢弃
        // prefixed 声明时须**记录其 CascadeOrder**——034 assert「whichever is greater in
        // the cascade order wins … regardless of whether the properties needed for
        // -webkit-line-clamp to do anything are present」：同元素双写（line-clamp +
        // -webkit-line-clamp）且 prefixed 级联更晚时，prefixed 胜出但 legacy 语义不适用
        // = **整条 no-op**（标准声明不回退应用）。旧行为只丢 prefixed → 标准照常 clamp
        // （034 5.23% 根因）。
        if decl.property.eq_ignore_ascii_case("-webkit-line-clamp") {
            if !has_legacy_webkit_box {
                let better = dropped_prefixed_best.as_ref().is_none_or(|b| decl.order > *b);
                if better {
                    dropped_prefixed_best = Some(decl.order.clone());
                }
                continue;
            }
            by_property.entry("-webkit-line-clamp").or_default().push(decl);
            continue;
        }
        // R3791：legacy `-webkit-box` display **块化**——解析器无对应 DisplayValue（声明
        // 被丢），未知元素（049 的自定义 `<clamp>`）used display 回退 initial inline →
        // R3776 inline 容器 clamp 排除命中 → clamp 完全不生效（5 行全显，应 4 行+省略号）。
        // css-overflow-3/046 assert：「-webkit-line-clamp causes display:-webkit-box to
        // create a block box」——vertical + clamp 上下文里 -webkit-box 创建**块盒**。
        // 现 legacy 上下文成立时把 display 声明改写为真实值（-webkit-box→block、
        // -webkit-inline-box→inline-block）作同 order 虚拟声明入槽——若同槽有更高优先级的
        // 普通 display 声明则照常胜出（作者显式 display 不被覆盖），否则块化生效。
        // 046（无 orient，非 legacy 上下文）不块化——其期望（flex 式单行居中）属 -webkit-box
        // 水平语义，独立 legacy 切片。
        if decl.property.eq_ignore_ascii_case("display") && has_legacy_webkit_box {
            let mapped = if is_legacy_webkit_box_value(decl.value) {
                if decl.value.trim().eq_ignore_ascii_case("-webkit-inline-box") {
                    "inline-block"
                } else {
                    "block"
                }
            } else {
                decl.value
            };
            by_property.entry(canonical).or_default().push(CascadedDeclaration {
                property: decl.property,
                value: mapped,
                order: decl.order,
            });
            continue;
        }
        by_property.entry(canonical).or_default().push(decl);
    }

    // R4184：非 legacy 上下文双写竞争（css-overflow-4 line-clamp-034）——prefixed 在级联中
    // 更晚（order 更大）时 prefixed 胜出，但其 legacy 语义在不带 -webkit-box 的元素上不适用
    // = 整条 no-op：标准 `line-clamp` 槽位一并移除（不回退应用，034 assert「regardless of
    // whether the properties needed for -webkit-line-clamp to do anything are present」）。
    // prefixed 更早（标准胜出）→ 标准照常应用（prefixed 声明已在分组时丢弃）。
    if !has_legacy_webkit_box
        && by_property.contains_key("line-clamp")
        && let Some(prefixed_best) = dropped_prefixed_best.as_ref()
    {
        let mut dummy = ComputedStyle::default();
        let mut std_best: Option<&CascadeOrder> = None;
        for d in by_property["line-clamp"].iter() {
            let valid = is_css_wide_keyword(d.value)
                || (!is_invalid_negative_length("line-clamp", d.value)
                    && !is_invalid_enum_value("line-clamp", d.value)
                    && is_cascade_value_valid("line-clamp", d.value, quirks, &mut dummy));
            if !valid {
                continue;
            }
            if std_best.is_none_or(|b| d.order > *b) {
                std_best = Some(&d.order);
            }
        }
        // prefixed 更晚（order 更大）→ prefixed 胜 → 整条 no-op；否则标准胜 → 照常。
        if std_best.is_none_or(|b| prefixed_best > b) {
            by_property.remove("line-clamp");
        }
    }

    // R3771：`line-clamp` 与 `-webkit-line-clamp` 双槽确定性合并（两者是同一 computed
    // 属性的 shorthand，css-overflow-3/4）。分槽分组后按各槽「最高优先级合法声明」的
    // CascadeOrder 决出唯一胜者槽位，移除败者槽——否则两键独立应用、先后随 HashMap
    // 迭代序随机（R2921 同款硬币翻转问题在合并层的再现）。
    // 胜者溯源：
    // ① prefixed 胜（legacy 上下文必有 box 声明）→ 把该组声明搬到 canonical `line-clamp`
    //   槽位 + 记 `prefixed_line_clamp_won`（结果表置合成键 `-webkit-line-clamp-origin`，
    //   inheritance 据此置 `line_clamp_legacy_webkit`：跨块 clamp pass 跳过、clamp 限自身
    //   IFC 语义）。
    // ② prefixed 胜且**非** legacy 上下文 → 不可能（非 legacy 上下文 prefixed 已在分组时
    //   丢弃，槽位不存在）。
    // ③ 标准 `line-clamp` 胜 → 照常，无标记。
    let mut prefixed_line_clamp_won = false;
    if by_property.contains_key("-webkit-line-clamp") {
        let slot_best_order = |decls: &[CascadedDeclaration<'a>]| -> Option<CascadeOrder> {
            let mut dummy = ComputedStyle::default();
            let mut best: Option<CascadeOrder> = None;
            for d in decls {
                let valid = is_css_wide_keyword(d.value)
                    || (!is_invalid_negative_length("line-clamp", d.value)
                        && !is_invalid_enum_value("line-clamp", d.value)
                        && is_cascade_value_valid("line-clamp", d.value, quirks, &mut dummy));
                if !valid {
                    continue;
                }
                if best.as_ref().is_none_or(|b| d.order > *b) {
                    best = Some(d.order.clone());
                }
            }
            best
        };
        let wk_best = slot_best_order(&by_property["-webkit-line-clamp"]);
        let std_best = by_property.get("line-clamp").and_then(|d| slot_best_order(d));
        // 胜者 = order 更大的槽；平局（相同 order 不可能——同 position 唯一）按 std 保守。
        let prefixed_won = match (wk_best, std_best) {
            (Some(wk), Some(std)) => wk > std,
            (Some(_), None) => true,
            (None, _) => false,
        };
        if prefixed_won {
            let wk_decls = by_property.remove("-webkit-line-clamp").unwrap_or_default();
            by_property.insert("line-clamp", wk_decls);
        } else {
            by_property.remove("-webkit-line-clamp");
        }
        prefixed_line_clamp_won = prefixed_won;
    }
    // R3771：`-webkit-line-clamp` 未出现在级联时（绝大多数元素），零额外开销。

    let mut result = HashMap::new();
    let mut winner_orders: HashMap<String, CascadeOrder> = HashMap::new();
    // k319（R5993）：revert 截止胜者旁表——键＝胜者经普通 `revert` 截止产生的属性，
    // 值＝**触发 revert 的 author 声明 order**（非截止产物 UA order）。inheritance
    // 消解面据此判定同槽物理 author 声明是否已被槽位级 origin 撤除（css-cascade-4
    // #default：author 槽位胜者若为 revert，该槽位整个 author origin 重级联）。
    let mut revert_won_original_orders: HashMap<String, CascadeOrder> = HashMap::new();
    // k270：var() 替换产物 revert 族级联重解释旁表（css-variables-1 §3
    // substitute-a-var＋css-cascade-4/5/7 revert 族）——胜者值含 var() 的属性
    // 记录其全部声明（值＋order），compute 站替换产物为关键字时按消费声明位置
    // 截止重选（[`kw_subst_cutoff_select`]）。字面关键字胜者已被上方 slow path
    // 消解（值不含 var()），不入表。ZW_REVERT_LAYER=0 时整域关闭（与
    // R2388/R5189 kill-switch 同域）。
    let mut kw_subst_decls: HashMap<String, Vec<KwSubstDecl>> = HashMap::new();

    // kill-switch `ZW_REVERT_LAYER=0`（default-on）：进程运行中 env 不变，读一次。
    let revert_layer_active = crate::env_cache::default_on("ZW_REVERT_LAYER");

    for (property, decls) in by_property {
        // CSS 规范：非法声明（盒模型尺寸属性的负长度，或有限关键字值属性的非法值）
        // 在级联时即按未声明处理，故较低优先级的合法声明可胜出。仅选最高优先级的合法
        // 声明；若该属性全部声明均非法（全为负值/全为无法解析的关键字值等），属性不
        // 进入级联结果，回退到初始值（width/height→auto、max-*→none、display→inline 等，
        // 由 default_impl 提供，均为 CSS 规范初始值）。
        //
        // 惰性探测（性能）：合法性探测结果（bool）只取决于值能否解析，与 dummy 状态无关
        //（apply.rs 唯一读字段的 light-dark 取参不影响「能否解析」），故探测顺序不影响
        // 结果。Fast path：一遍线性扫描 + 探测，取「最高 order 的合法声明」（max-by-order，
        // 与旧「全量过滤 + 降序取首个」等价），**不排序、不分配**——常见页面每个属性仅
        // 1 个候选，或胜出者即最高优先级（只探测到胜出者为止，N 次 apply-on-dummy 全量
        // 解析 → 常见 1 次）。
        //
        // R2388：`revert-layer`（CSS Cascade 5 §6.1）须回退到「更低优先级层」的值——当
        // 某属性最高优先级合法声明是 revert-layer 时，跳过该声明所属 tier（同
        // origin+important+layer 的声明组），取下一更低优先级 tier 的胜出声明。revert-layer
        // 罕见 → 仅在检测到合法 revert-layer 声明时走 slow path（排序 + tier 回退），
        // 全部 tier 均 revert-layer → 保留最高声明值（即 revert-layer 关键字）交
        // inheritance.rs 按 ≈unset 解析（不破坏 R2386「lone revert-layer 通过 cascade」）。
        // R5189：普通 `revert`（css-cascade-4 #default）同理走 slow path——触发整个
        // origin 截止（revert-val-001：display:revert 应回退 UA div display:block）；
        // 无更低 origin 声明时保留关键字交 inheritance（同 lone revert-layer 语义）。
        // kill-switch `ZW_REVERT_LAYER=0` 关闭时 revert-layer/revert 是普通 CSS-wide 值，
        // 永不走 slow path。
        let mut dummy = ComputedStyle::default();
        let mut best: Option<&CascadedDeclaration> = None;
        let mut saw_revert_layer = false;
        let mut saw_revert = false;
        // k380：subgrid 侧槽旁表胜者（fast/slow 两路共用捕获，max-order 幂等）。
        let mut subgrid_best: Option<&CascadedDeclaration> = None;
        for d in &decls {
            // k380：subgrid 文法声明不入 typed 级联竞争——k380 前该文法在解析层
            // 弃置、声明按未声明处理（下位合法声明照常胜出，subgrid-baseline-011
            // 域 cascade-fallthrough 布局世界恒等）；此处旁表捕获最高优先级
            // canonical subgrid 声明值，经 `@subgrid-` 伪键（inheritance 主循环后
            // 延迟应用）写 raw-only 侧槽供 gCS resolved 通道消费。畸形 subgrid 形
            // 旁表同样弃置（valid 探测不过）。
            // <https://drafts.csswg.org/css-grid-2/#subgrids>
            if matches!(property, "grid-template-columns" | "grid-template-rows")
                && crate::property::grid_subgrid::is_grid_template_subgrid_value(d.value)
            {
                if is_cascade_value_valid(property, d.value, quirks, &mut dummy)
                    && subgrid_best.is_none_or(|b| d.order > b.order)
                {
                    subgrid_best = Some(d);
                }
                continue;
            }
            // CSS-wide 关键字（inherit/initial/unset/revert/revert-layer）对任何属性都合法，
            // 由 inheritance/compute pass 解析——须短路，否则会被 is_invalid_enum_value
            // 误判为非法（如 `display: initial` parse_display 返 None → 被丢，display 不重置）。
            let valid = is_css_wide_keyword(d.value)
                || (!is_invalid_negative_length(property, d.value)
                    && !is_invalid_enum_value(property, d.value)
                    && is_cascade_value_valid(property, d.value, quirks, &mut dummy));
            if !valid {
                continue;
            }
            if revert_layer_active && is_revert_layer_value(d.value) {
                saw_revert_layer = true;
                continue;
            }
            if revert_layer_active && is_revert_value(d.value) {
                saw_revert = true;
                continue;
            }
            if best.is_none_or(|b| d.order > b.order) {
                best = Some(d);
            }
        }
        if !saw_revert_layer && !saw_revert {
            if let Some(b) = best {
                result.insert(property.to_string(), b.value.to_string());
                winner_orders.insert(property.to_string(), b.order.clone());
                record_kw_subst_decls(&mut kw_subst_decls, revert_layer_active, property, &decls, b.value);
            }
            // k380：旁表胜者入 `@subgrid-` 伪键（typed 竞争外；inheritance 主循环
            // 后延迟应用 raw-only 侧槽，顺序硬币同 R4448 族规避）。
            if let Some(sb) = subgrid_best {
                result.insert(format!("@subgrid-{}", property), sb.value.to_string());
            }
            continue;
        }

        // Slow path（含合法 revert-layer）：降序探测 + 层截止回退（语义见 effective_cascade_value 注释）。
        // R4245：排序用 spec 语义键 cascade_slow_key（important 分区层序反转：早层 > 晚层、
        // unlayered 最低——revert-layer-005：L2 的 revert-layer!important 须胜 L3 red!important；
        // 全局 Ord（sort_key）保持旧序不动，slow path 仅 revert-layer 页进入，爆炸半径限于该族）。
        let mut sorted: Vec<&CascadedDeclaration> = decls.iter().collect();
        sorted.sort_by_key(|a| std::cmp::Reverse(cascade_slow_key(&a.order)));
        let mut first_valid: Option<&CascadedDeclaration> = None;
        let mut winner: Option<&CascadedDeclaration> = None;
        // R4245：revert-layer 触发后的层截止——只考虑「更靠下级联上下文」（同 origin：
        // layered < unlayered < style 属性）的声明，同层及更上层（含任何 importance，per
        // cascade-5「roll back the cascade to the previous layer」移除不区分 importance）
        // 一并移除。多层嵌套 revert-layer 逐层更新截止。
        let mut cutoff: Option<(Origin, CascadeCtx)> = None;
        // R5189：普通 `revert`（css-cascade-4 #default）回退**整个 origin**——声明所在
        // origin 的全部上下文（任何 layer/style 属性，不区分 importance）与更高 origin
        // 一并移除，只允许更低 origin 的声明参与；无更低声明则保留关键字交 inheritance
        // （继承属性→父值、非继承属性→初始值，同既有 resolve_keyword Revert 臂）。
        // revert-val-001：author `display:revert` 应回退到 UA div display:block。
        let mut revert_cutoff: Option<Origin> = None;
        // k319：触发 revert 截止的声明 order——胜者产生时记入 revert_won 旁表（值
        // 用触发声明 order 而非截止产物 order，槽位级竞争比较需 author 段原始位次）。
        let mut revert_cutoff_decl_order: Option<CascadeOrder> = None;
        for d in &sorted {
            // k380：同 fast path——subgrid 声明不入 typed 竞争（含 first_valid 面）、
            // 旁表捕获（共用 subgrid_best，max-order 幂等）。
            if matches!(property, "grid-template-columns" | "grid-template-rows")
                && crate::property::grid_subgrid::is_grid_template_subgrid_value(d.value)
            {
                if is_cascade_value_valid(property, d.value, quirks, &mut dummy)
                    && subgrid_best.is_none_or(|b| d.order > b.order)
                {
                    subgrid_best = Some(d);
                }
                continue;
            }
            let valid = is_css_wide_keyword(d.value)
                || (!is_invalid_negative_length(property, d.value)
                    && !is_invalid_enum_value(property, d.value)
                    && is_cascade_value_valid(property, d.value, quirks, &mut dummy));
            if !valid {
                continue;
            }
            if first_valid.is_none() {
                first_valid = Some(d);
            }
            if revert_layer_active && is_revert_layer_value(d.value) {
                cutoff = Some((d.order.origin, CascadeCtx::of(&d.order)));
                continue;
            }
            if revert_layer_active && is_revert_value(d.value) {
                revert_cutoff = Some(d.order.origin);
                revert_cutoff_decl_order = Some(d.order.clone());
                continue;
            }
            if let Some(origin) = &revert_cutoff {
                // R5189：revert 截止——同 origin（任何上下文）全部移除，只认更低 origin。
                if (d.order.origin as u8) < (*origin as u8) {
                    winner = Some(d);
                    break;
                }
                continue;
            }
            if let Some((origin, ctx)) = &cutoff {
                // R2388/cascade-5：同 origin 无更低上下文 → 行为同 revert，继续向更低
                // origin（user → UA）回退（revert-layer-006：unlayered display:revert-layer
                // 应落到 UA display:block）。allowed = 更低 origin，或同 origin 更低上下文。
                let lower_origin = (d.order.origin as u8) < (*origin as u8);
                if lower_origin || (d.order.origin == *origin && ctx.allows_below(&d.order)) {
                    winner = Some(d);
                    break;
                }
                continue;
            }
            winner = Some(d);
            break;
        }
        if let Some(w) = winner.or(first_valid) {
            // R5991（k317）：revert-* 截止无更低声明（winner None，胜者＝顶部 revert-*
            // 关键字）＋逻辑别名属性 → 规范语义「as if the property was not declared」
            // （css-cascade-5 #revert-layer），跳过插入。保留关键字若入结果，inheritance
            // 主循环 RevertLayer/Revert 臂按 ≈unset→initial **立即**写物理槽（R4448 延迟
            // ＋R4449 CascadeOrder 消解只覆盖 Concrete 臂）——`all: revert-layer` 的逻辑
            // 孪生（inline-size/block-size 与 width/height 同槽）按胜者 map 迭代序覆写同槽
            // 物理 Concrete 胜者＝per-render 硬币（revert-layer-003：w 100/784、h 100/0
            // 独立翻面；同进程孪生双渲染翻面现行实证，勘形账 .acceptance/wptfyi-css/k317/）。
            // 非继承属性缺席 ≡ initial（inheritance 填充循环只补继承属性）：无物理胜者时
            // 行为不变（lone `all` 页保持 R2386 ≈unset 结果），有物理 Concrete 胜者时物理
            // 胜者存活＝规范要求。物理属性 lone revert-layer（R2386）与 revert-006 UA
            // origin 回退均非逻辑别名名，不受影响。
            // https://drafts.csswg.org/css-cascade-5/#revert-layer
            let retained_keyword = winner.is_none() && is_css_wide_keyword(w.value);
            // k381：revert 族保留键的槽位孪生弃置——简写名（known_properties 含
            // "font" 等，`all` 展开按注册表生成简写名 virtual；`margin: revert-layer`
            // 直写形经 expand_shorthands css-wide 不展开同样以简写名到达）与物理
            // 别名（margin-top 等）的保留 revert 键入 result 后，apply/延迟臂按
            // unset 语义组写物理槽：简写名组写与同 map 长手 UA 胜者的先后随
            // HashMap 迭代序＝per-render 硬币（探针 A6 六跑 4/2 翻面，inherit.rs
            // "font" 组继承臂写 font_style 实证）；物理 revert-layer 别名经 R4449
            // 槽位仲裁 CascadeOrder 消解——author order 恒 > UA order，确定性压掉
            // UA 逻辑胜者（blockquote margin 16px→0px 恒红，探针 C2/B3）。revert
            // 族键不可自洽解析（语义＝回退更低 tier，需同 map 内长手/UA 条目携带
            // 该信息），弃置后孤立形 absent ≡ 非继承 initial ≡ 既有 unset 简化语义
            // 零漂移。裸 `revert` 在物理别名名下保留（find_revert_fallback 槽映射
            // 臂工作正常，revert-val-005 通道）；inherit/initial/unset 自洽解析
            // 保留不动。
            // https://drafts.csswg.org/css-cascade-5/#revert-layer
            let retained_revert_slot_twin = retained_keyword
                && (is_revert_layer_value(w.value) || is_revert_value(w.value))
                && (crate::shorthand::is_shorthand_property(property)
                    || (is_revert_layer_value(w.value)
                        && crate::inheritance::is_physical_alias_property_name(property)));
            if !retained_keyword
                || (!crate::inheritance::is_logical_property_name(property) && !retained_revert_slot_twin)
            {
                // k319（R5993）：revert-won 键入旁表，两形——截止产物胜者（revert
                // 截止后取到更低 origin 声明，值已非 "revert" 文本）与保留裸 `revert`
                // 关键字形（无更低 origin 候选，交 inheritance 回退）。记录值＝触发
                // revert 的声明 order（author 段原始位次，槽位级竞争比较用）。
                // revert-layer 域（R5991/k317）不入表：层回退语义不撤 author origin。
                // https://drafts.csswg.org/css-cascade-4/#default
                let revert_won = (winner.is_some() && revert_cutoff_decl_order.is_some())
                    || (winner.is_none() && w.value.trim() == "revert");
                if revert_won {
                    let trigger_order = if winner.is_some() {
                        revert_cutoff_decl_order.clone().expect("checked above")
                    } else {
                        w.order.clone()
                    };
                    revert_won_original_orders.insert(property.to_string(), trigger_order);
                }
                result.insert(property.to_string(), w.value.to_string());
                winner_orders.insert(property.to_string(), w.order.clone());
                record_kw_subst_decls(&mut kw_subst_decls, revert_layer_active, property, &decls, w.value);
            }
            // k380：旁表胜者入 `@subgrid-` 伪键（slow path 结论；fast path 结论同构）。
            if let Some(sb) = subgrid_best {
                result.insert(format!("@subgrid-{}", property), sb.value.to_string());
            }
        }
    }

    // R3771：prefixed 胜出溯源键（见分组合并注释）。inheritance 主循环 apply no-op，
    // 循环后读取置 `line_clamp_legacy_webkit`。
    if prefixed_line_clamp_won {
        result.insert("-webkit-line-clamp-origin".to_string(), "true".to_string());
    }

    // R5401：legacy `-webkit-box` 水平语义 flex 映射溯源（css-overflow-3 同款机制）。
    // 仅当 display 槽位胜者的 order 属映射虚拟声明集时置合成键 `-webkit-box-flex-origin`
    // （inheritance 主循环 apply no-op，循环后读取置 `legacy_webkit_box_flex`）；作者显式
    // display:flex/inline-flex 胜出时不置——元素是真 flex，现代 align-* 照常适用。
    if has_legacy_box_horizontal
        && let Some(w) = winner_orders.get("display")
        && mapped_legacy_display_orders.iter().any(|o| o == w)
    {
        result.insert("-webkit-box-flex-origin".to_string(), "true".to_string());
    }

    // KC-5-B：`contain-intrinsic-size` 简写槽与 width/height 长手槽确定性合并
    //（R3771 line-clamp 同款硬币翻转问题——三槽并存各自 apply 写重叠 struct
    // 字段，先后随 HashMap 迭代序随机＝run-to-run 非确定，computed 页
    // P2F=5 根因）。spec 语义：简写即双长手语法糖，逐轴按各槽胜者 order 决
    // 出，合成单简写值入 canonical 槽并移除长手槽——apply 面只见唯一 cis
    // 条目。简写值 css-wide/文法外（不可逐轴拆）退槽级 order 决胜（简写胜
    // →长手槽移除、败→简写槽移除，仍确定性）。
    {
        let sh_key = "contain-intrinsic-size";
        let w_key = "contain-intrinsic-width";
        let h_key = "contain-intrinsic-height";
        let sh_order = winner_orders.get(sh_key);
        let w_order = winner_orders.get(w_key);
        let h_order = winner_orders.get(h_key);
        if w_order.is_some() || h_order.is_some() {
            let sh_val = result.get(sh_key).cloned();
            let w_val = result
                .get(w_key)
                .map(|v| v.as_str())
                .filter(|v| !is_css_wide_keyword(v))
                .map(str::to_string);
            let h_val = result
                .get(h_key)
                .map(|v| v.as_str())
                .filter(|v| !is_css_wide_keyword(v))
                .map(str::to_string);
            let sh_axes = sh_val
                .as_deref()
                .filter(|v| !is_css_wide_keyword(v))
                .and_then(cis_split_shorthand_axes);
            // 逐轴胜者：order 更大者（同 order 不可能——同 position 唯一，
            // R3771 同注）；长手值 css-wide 不作轴候选。
            let a0 = match (&w_val, w_order) {
                (Some(wv), Some(wo)) if sh_order.is_none_or(|so| wo > so) => Some(wv.clone()),
                _ => sh_axes.as_ref().map(|a| a[0].clone()).or(w_val.clone()),
            };
            let a1 = match (&h_val, h_order) {
                (Some(hv), Some(ho)) if sh_order.is_none_or(|so| ho > so) => Some(hv.clone()),
                _ => sh_axes.as_ref().map(|a| a[1].clone()).or(h_val.clone()),
            };
            if let (Some(a0), Some(a1)) = (a0, a1) {
                let merged = format!("{a0} {a1}");
                let base_order = [sh_order, w_order, h_order]
                    .into_iter()
                    .flatten()
                    .max()
                    .cloned()
                    .expect("longhand slot present ⇒ its order present");
                result.remove(w_key);
                result.remove(h_key);
                result.insert(sh_key.to_string(), merged);
                winner_orders.remove(w_key);
                winner_orders.remove(h_key);
                winner_orders.insert(sh_key.to_string(), base_order);
            } else if let Some(so) = sh_order {
                let lh_max = [w_order, h_order].into_iter().flatten().max();
                if lh_max.is_none_or(|m| so >= m) {
                    result.remove(w_key);
                    result.remove(h_key);
                    winner_orders.remove(w_key);
                    winner_orders.remove(h_key);
                } else {
                    result.remove(sh_key);
                    winner_orders.remove(sh_key);
                }
            }
        }
    }

    // k319（R5993）：UA 段回退旁表构建——存在 author origin 裸 `revert` 胜者时把 UA
    // 段 owned 化（String 克隆仅 revert 页付费，且级联缓存命中页零重复）。胜者 origin
    // 判定防 UA/user sheet 自身 revert 误触发（UA revert 无更下层来源，维持 unset
    // 简化语义）；值精确匹配 `revert` 与 resolve_keyword 关键字判定恒等（上游已
    // 规范化小写）。
    // https://drafts.csswg.org/css-cascade-4/#default
    let has_author_revert_winner = result
        .iter()
        .any(|(k, v)| v.trim() == "revert" && winner_orders.get(k).is_some_and(|o| o.origin == Origin::Author));
    let ua_fallback_segment = has_author_revert_winner.then_some(ua_segment_refs);

    (
        result,
        winner_orders,
        custom_revert_fallbacks,
        kw_subst_decls,
        ua_fallback_segment,
        revert_won_original_orders,
    )
}

/// KC-5-B：contain-intrinsic-size 简写值 → 双轴（css-sizing-4 §8 轴文法：
/// `auto` 吸附后随长度 token、`none` 独立单轴、裸 `<length>` 单轴；单轴复制
/// 双轴）。文法外（含裸 `auto`——decl 门同拒）返 None。
fn cis_split_shorthand_axes(value: &str) -> Option<[String; 2]> {
    let toks: Vec<&str> = value.split_whitespace().collect();
    let mut axes: Vec<String> = Vec::new();
    let mut i = 0usize;
    while i < toks.len() {
        let axis = if toks[i].eq_ignore_ascii_case("auto") {
            let next = toks.get(i + 1)?;
            i += 2;
            format!("{} {}", toks[i - 2], next)
        } else {
            let t = toks[i];
            i += 1;
            t.to_string()
        };
        if axes.len() == 2 {
            return None;
        }
        axes.push(axis);
    }
    match axes.len() {
        1 => Some([axes[0].clone(), axes[0].clone()]),
        2 => Some([axes[0].clone(), axes[1].clone()]),
        _ => None,
    }
}

/// 值是否为 `revert-layer` 关键字（R2388 tier 回退触发条件）。
fn is_revert_layer_value(value: &str) -> bool {
    value.trim().eq_ignore_ascii_case("revert-layer")
}

/// 值是否为普通 `revert` 关键字（R5189 origin 回退触发条件；不匹配 `revert-layer`）。
fn is_revert_value(value: &str) -> bool {
    value.trim().eq_ignore_ascii_case("revert")
}

/// R4245：级联上下文（slow path revert-layer 层截止用）。
///
/// cascade-5 的「cascade contexts」：style 属性 > unlayered > 各 @layer（normal 序）；
/// revert-layer 的回退语义 = 「roll back the cascade to the previous context」——移除
/// 当前上下文及其上方的全部声明（不区分 importance），取余下声明的级联胜者。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CascadeCtx {
    /// style 属性上下文（最高）。
    StyleAttr,
    /// 未分层作者声明。
    Unlayered,
    /// @layer i（i 越大越靠上）。
    Layer(usize),
}

impl CascadeCtx {
    fn of(order: &CascadeOrder) -> Self {
        if order.style_attribute {
            CascadeCtx::StyleAttr
        } else {
            match order.layer_index {
                None => CascadeCtx::Unlayered,
                Some(i) => CascadeCtx::Layer(i),
            }
        }
    }

    /// `order` 是否位于该上下文**之下**（即 revert-layer 回退后可参与的声明）。
    fn allows_below(&self, order: &CascadeOrder) -> bool {
        if order.style_attribute {
            return false;
        }
        match self {
            CascadeCtx::StyleAttr => true, // style 之下 = unlayered + 全部 layered
            CascadeCtx::Unlayered => order.layer_index.is_some(),
            CascadeCtx::Layer(i) => order.layer_index.is_some_and(|j| j < *i),
        }
    }
}

/// 函数透传 CSS 宽关键字回退旁表槽（k159，css-cascade-5 §revert-layer ＋
/// csswg-drafts#10443 revert-rule；<https://drafts.csswg.org/css-mixins-1/>）。
/// `0` = revert-rule 回退目标：级联排序序中紧邻次优声明值；`1` =
/// revert-layer 回退目标：剔除排序首位声明所属 cascade context 后的次优声明值。
pub(crate) type CustomKwFallback = (Option<String>, Option<String>);

/// 为 custom property 声明预置「次优声明」回退旁表（k159）。
///
/// `@function` result 产出 `revert-layer`/`revert-rule` 时，compute 期替换产物为
/// 关键字——级联期 cascaded 值是 `<dashed-function>` 调用文本（关键字不可见，
/// R2388 直写形 slow path 不触发），须在级联期预置排序序次优声明值供消费臂
/// （lib.rs k121 臂）回溯。仅 `--` 开头属性参与（函数消费臂只落 custom 槽）；
/// 元素无 `--*` 声明时返回空表零开销。每属性声明数 <2 时两槽皆无处可去，不入表
///（消费臂转 absent）。
///
/// 两槽恒产出（不判胜者值形态）：产物非关键字时消费臂不读表，零误伤。回退值
/// 若仍为 CSS 宽关键字（含 revert 族），落表原样透传不再二次解释——FIXME(k159+)：
/// 关键字回退值的递归解释（initial→absent 等）。
pub(crate) fn compute_custom_kw_fallbacks(
    declarations: &[CascadedDeclaration<'_>],
) -> HashMap<String, CustomKwFallback> {
    let mut by_prop: HashMap<&str, Vec<&CascadedDeclaration<'_>>> = HashMap::new();
    for d in declarations {
        if d.property.starts_with("--") {
            by_prop.entry(d.property).or_default().push(d);
        }
    }
    if by_prop.is_empty() {
        return HashMap::new();
    }
    let mut out: HashMap<String, CustomKwFallback> = HashMap::new();
    for (prop, decls) in by_prop {
        if decls.len() < 2 {
            continue;
        }
        let mut sorted: Vec<&CascadedDeclaration<'_>> = decls.clone();
        // R4245 排序键复用（important 分区层序反转同 slow path 语义）。
        sorted.sort_by_key(|a| std::cmp::Reverse(cascade_slow_key(&a.order)));
        // revert-rule：排序序中首个**异规则**且非链中字面 `revert-rule` 的次优
        //（k272 rule_seq 粒度——§7.3.6 规则视同不存在：同规则靠前声明不作回退
        // 目标；中间规则的字面 revert-rule 按重放语义续入排除集，
        // revert-rule-custom-property rule3→rule2→rule1 链）。回退值仍为其他
        // 关键字（--g() 调用文本递归产物等）不在此递归解释——FIXME(k159+)：
        // 由消费臂按关键字语义续解。
        let mut excluded_rules: std::collections::HashSet<u32> = std::collections::HashSet::new();
        excluded_rules.insert(sorted[0].order.rule_seq);
        let mut rule: Option<String> = None;
        for d in &sorted {
            if excluded_rules.contains(&d.order.rule_seq) {
                continue;
            }
            if is_revert_rule_value(d.value) {
                excluded_rules.insert(d.order.rule_seq);
                continue;
            }
            rule = Some(d.value.trim().to_string());
            break;
        }
        // revert-layer：剔除排序首位所属 cascade context 后的次优（context 粒度）。
        let top_ctx = CascadeCtx::of(&sorted[0].order);
        let layer = sorted
            .iter()
            .find(|d| top_ctx.allows_below(&d.order))
            .map(|d| d.value.trim().to_string());
        if rule.is_some() || layer.is_some() {
            out.insert(prop.to_string(), (rule, layer));
        }
    }
    out
}

/// k270：var() 替换产物 revert 族级联重解释旁表条目——单条声明的值与级联序。
/// （css-variables-1 §3 substitute-a-var：替换产物 CSS-wide 关键字按消费声明在
/// 级联层重解释；<https://drafts.csswg.org/css-variables-1/#substitute-a-var>）
#[derive(Debug, Clone)]
pub struct KwSubstDecl {
    /// 声明值原文（含可能的 var() 形）。
    pub value: String,
    /// 声明级联序（与胜者旁表同源 `CascadeOrder`）。
    pub order: CascadeOrder,
}

/// k270 旁表登记：胜者值含 var() 时记录该属性全部声明（值＋order）。
/// k272：胜者为裸 `revert-rule` 时同样登记——字面 `revert-rule` 不触发 slow path
///（非 revert/revert-layer），级联保留关键字交 4.53 站按规则粒度重选。
/// 字面 revert/revert-layer 胜者已被 slow path 消解（值不含 var()），不入表。
/// k273：胜者值含 attr()/if() 调用时同样登记——替换产物（attr fallback／if()
/// 支路）可为 revert 族关键字，4.53 站 kw_name 门保证非关键字产物零动作，
/// 4.77 站消费 post-substitution 产物（css-values-5 §attr-notations/
/// §if-notation 产物关键字按消费声明级联语义）。
fn record_kw_subst_decls(
    table: &mut HashMap<String, Vec<KwSubstDecl>>,
    active: bool,
    property: &str,
    decls: &[CascadedDeclaration<'_>],
    winner_value: &str,
) {
    if active
        && (contains_var_function(winner_value)
            || is_revert_rule_value(winner_value)
            || zero_css_parser::values::has_attr_call(winner_value)
            || crate::if_function::has_if_call(winner_value))
    {
        table.insert(
            property.to_string(),
            decls
                .iter()
                .map(|d| KwSubstDecl {
                    value: d.value.to_string(),
                    order: d.order.clone(),
                })
                .collect(),
        );
    }
}

/// k270：var() 替换产物 revert 族级联截止重选（compute 站替换后代级联回退）。
///
/// 替换产物整值为 `revert`/`revert-layer`/`revert-rule` 时，按消费声明（pass-1
/// 胜者，`winner_order`）的级联位置重解释——语义与字面关键字 slow path（R2388/
/// R5189）一致：
/// - `revert`：origin 截止——同 origin 全部上下文移除，取更低 origin 次优；
/// - `revert-layer`：cascade context 截止——同 context 及以上移除（多层嵌套
///   逐层更新），同 origin 更低 context 或更低 origin 次优；
/// - `revert-rule`：规则截止（k272，css-cascade-5 §7.3.6「as if the current
///   style rule had not been present at all」）——消费声明所属**样式规则**的
///   全部声明一并排除（同块靠前声明同规则同灭），取其余排序次优；链式：余下
///   声明为字面 `revert-rule` 时其规则续入排除集（revert-rule-basic「A chain
///   of revert-rule works」）。
///
/// 剩余声明中出现字面 revert/revert-layer 时链式更新截止（与 slow path 同款
/// 循环语义）。截止耗尽（无参与声明）→ `None`＝保持现状（常规属性交
/// inheritance lone 关键字 ≈unset 解析；`--*` 键交 gather step 2.5 既有除名处置）。
pub(crate) fn kw_subst_cutoff_select(
    property: &str,
    decls: &[KwSubstDecl],
    winner_order: &CascadeOrder,
    keyword: &str,
    quirks: bool,
    dummy: &mut ComputedStyle,
) -> Option<(String, CascadeOrder)> {
    // 与 slow path 同款：spec 语义键降序（R4245 important 分区层序反转）。
    let mut sorted: Vec<&KwSubstDecl> = decls.iter().collect();
    sorted.sort_by_key(|a| std::cmp::Reverse(cascade_slow_key(&a.order)));
    let mut cutoff: Option<(Origin, CascadeCtx)> = None;
    let mut revert_cutoff: Option<Origin> = None;
    if keyword.eq_ignore_ascii_case("revert-layer") {
        cutoff = Some((winner_order.origin, CascadeCtx::of(winner_order)));
    } else if keyword.eq_ignore_ascii_case("revert") {
        revert_cutoff = Some(winner_order.origin);
    }
    // k272：revert-rule 规则排除集（胜者规则种子；链式字面 revert-rule 续入）。
    let rule_cutoff = keyword.eq_ignore_ascii_case("revert-rule");
    let mut excluded_rules: std::collections::HashSet<u32> = std::collections::HashSet::new();
    if rule_cutoff {
        excluded_rules.insert(winner_order.rule_seq);
    }
    for d in &sorted {
        // k380：subgrid 文法声明不入 typed 截止重选——pass-1 级联已按弃置同构排除
        // （旁表胜者另行应用），重选面保持 base 世界「未声明」语义。
        if matches!(property, "grid-template-columns" | "grid-template-rows")
            && crate::property::grid_subgrid::is_grid_template_subgrid_value(&d.value)
        {
            continue;
        }
        let valid = is_css_wide_keyword(&d.value)
            || (!is_invalid_negative_length(property, &d.value)
                && !is_invalid_enum_value(property, &d.value)
                && is_cascade_value_valid(property, &d.value, quirks, dummy));
        if !valid {
            continue;
        }
        if rule_cutoff {
            if excluded_rules.contains(&d.order.rule_seq) {
                continue;
            }
            if is_revert_rule_value(&d.value) {
                excluded_rules.insert(d.order.rule_seq);
                continue;
            }
        }
        if is_revert_layer_value(&d.value) {
            cutoff = Some((d.order.origin, CascadeCtx::of(&d.order)));
            continue;
        }
        if is_revert_value(&d.value) {
            revert_cutoff = Some(d.order.origin);
            continue;
        }
        if let Some(origin) = &revert_cutoff {
            // R5189 同款：revert 截止——同 origin 全部移除，只认更低 origin。
            if (d.order.origin as u8) < (*origin as u8) {
                return Some((d.value.clone(), d.order.clone()));
            }
            continue;
        }
        if let Some((origin, ctx)) = &cutoff {
            // R2388 同款：同 origin 无更低上下文 → 行为同 revert 继续向更低
            // origin 回退。
            let lower_origin = (d.order.origin as u8) < (*origin as u8);
            if lower_origin || (d.order.origin == *origin && ctx.allows_below(&d.order)) {
                return Some((d.value.clone(), d.order.clone()));
            }
            continue;
        }
        return Some((d.value.clone(), d.order.clone()));
    }
    None
}

/// R4245：slow path 的 spec 语义排序键（降序）。
///
/// 与 [`CascadeOrder::sort_key`]（全局 Ord，兼容旧序）不同：important 分区**反转层序**
///（cascade-5：important 时早层胜、unlayered 最低）——revert-layer-005：L2 的
/// revert-layer!important 须胜 L3 red!important（旧序 L3 胜 → revert 不触发 → 恒红）。
/// 仅 revert-layer 页进入 slow path，此键不影响普通页面。
fn cascade_slow_key(order: &CascadeOrder) -> (bool, u8, u8, u64, (u32, u32, u32), usize) {
    let origin_priority = if order.important {
        match order.origin {
            Origin::UserAgent => 2,
            Origin::User => 1,
            Origin::Author => 0,
        }
    } else {
        match order.origin {
            Origin::Author => 2,
            Origin::User => 1,
            Origin::UserAgent => 0,
        }
    };
    // 树上下文轴（45 号 M1，CSS Scoping §5）：语义与 sort_key 同——normal 外层胜、
    // important 内层胜。既有声明恒 0 → 同值落入后轴，非 shadow 页零变化。
    let tree_ctx_priority = if order.important {
        order.tree_context
    } else {
        1 - order.tree_context
    };
    let ctx_rank = match (order.style_attribute, order.important, order.layer_index) {
        (true, _, _) => u64::MAX, // style 属性上下文恒最高
        // normal：layered(i) < unlayered < style
        (false, false, None) => u64::MAX - 1,
        (false, false, Some(i)) => i as u64,
        // important：unlayered < layered 反转（早层 > 晚层）
        (false, true, None) => 0,
        (false, true, Some(i)) => (usize::MAX as u64) - i as u64,
    };
    (
        order.important,
        origin_priority,
        tree_ctx_priority,
        ctx_rank,
        order.specificity,
        order.position,
    )
}

/// 级联合法性探测：声明值能否被 apply 解析（drop-if-invalid 语义）。
///
/// 用 apply-on-dummy（调真实 `apply_property_value_with_quirks`）而非 `is_property_supported`，
/// 因后者用简化 parser（parse_length 不含 calc）会误丢合法值——apply-on-dummy 与生产 apply
/// 完全一致的解析路径（含 calc/min/max/clamp、quirks 宽容、shorthand 展开）。
///
/// **例外**（须保留，不丢）：
/// - 自定义属性 `--foo`：由 gather_custom_properties 处理（var() 解析源），apply 不识别。
/// - 含 `var(` 的值：var() 在 cascade 之后才解析（resolve_var_in_cascaded），此时未知合法
///   性，留给解析 + apply 阶段处理。
/// - 含 `env(` 的值：env() 与 var() 同在 computed-value 阶段替换，cascade 阶段不能用
///   未替换字面量预判消费方 grammar。
/// - CSS-wide 关键字（inherit/initial/unset/revert）：合法但由 inheritance/compute pass 处理
///   （非 apply 直接解析），apply 返 false（driving：max-width-104/max-height-104/height-inherit-001
///   `max-width: inherit` 等曾被误丢）。
///
/// driving：keywords-000（`background: "red"` string 值 apply 拒绝 → 丢，下个合法 green 胜出）。
/// 未知属性 apply 亦返 false → 丢（CSS：未知属性忽略；ZW 原本 apply 也忽略，渲染不变）。
fn is_cascade_value_valid(property: &str, value: &str, quirks: bool, dummy: &mut ComputedStyle) -> bool {
    // animation-range 简写展开内部哨兵（normal 混排长手经简写整体合法）。
    if value.starts_with("\u{1}zw-ar-internal\u{1}") {
        return true;
    }
    // k277（SVG 2 Appendix M presentation attributes）：无 typed 槽子集——
    // 承载通道属性，声明值级联面不裁（apply 无臂 oracle 必拒；gCS 暴露面吃
    // 指定值 echo，合法性域=值域外的 token 流保形）。var()/CSS-wide 同口径
    // 提前放行；替换函数形交 4.5 站替换后仍由本表承载（值即终形）。
    // <https://drafts.fxtf.org/svg2/attendee.html#presentation-attributes>
    if matches!(
        property,
        "alignment-baseline"
            | "baseline-shift"
            | "color-interpolation-filters"
            | "dominant-baseline"
            | "fill-opacity"
            | "fill-rule"
            | "flood-color"
            | "flood-opacity"
            | "glyph-orientation-vertical"
            | "kerning"
            | "lighting-color"
            | "stop-color"
            | "stop-opacity"
            | "stroke-dasharray"
            | "stroke-dashoffset"
            | "stroke-linecap"
            | "stroke-linejoin"
            | "stroke-miterlimit"
            | "stroke-opacity"
            | "text-anchor"
    ) {
        return true;
    }
    if property.starts_with("--")
        // pending-substitution 哨兵形（zw-random-pending，kc5r88 Arm B；R2873 var
        // 哨兵此前经下方 contains_var_function 文本扫描早出——random 哨兵 payload
        // 同构但纯 random 形无 var 词，落入下方 random 臂：SENTINEL 播种替换后的
        // **哨兵文本**进 apply oracle 恒拒 → 级联把 pending 简写按 invalid 误丢
        // （r88 探针实证 margin 简写 5 键零翻面）。哨兵为引擎内部形（作者面不可
        // 达），合法性待 compute 期代入后由 4.6/4.85 展开站与 apply 消费，级联面
        // 与 var 臂同口径提前放行。
        || value.starts_with(crate::shorthand::ZWSP_SENTINEL_PREFIX)
        || contains_var_function(value)
        || contains_env_function(value)
        // css-mixins-1 §3：`<dashed-function>` 替换函数形（k125）——解析/级联
        // 面不查值域文法（替换函数同 var() 口径），合法性待 4.755 站替换后由
        // apply 消费裁决；调用不可解（未注册名/求值失败/调用环）→ 站保留原
        // 文或移除声明（IACVT），级联面不可判定 → 提前放行。
        // https://drafts.csswg.org/css-mixins-1/#substitute-a-dashed-function
        || crate::custom_function::has_dashed_function_call(value)
        || is_css_wide_keyword(value)
    {
        return true;
    }
    // CSS Values 5 §attr-notations：attr() 替换函数形——真调用（词边界+字面
    // 状态机甄别，dataattr( 词假阳不认）文法 valid → 延迟 compute 期元素级
    // 替换后裁决（4.75 步；级联面无属性表，合法性不可判定——同 var() 提前
    // 放行）；文法 invalid（attr(!)/type(<invalid>) 等）→ 级联丢（写面
    // validate_decl_value 对未实现函数原文放行 store，此门收口）。
    // https://drafts.csswg.org/css-values-5/#attr-notations
    if zero_css_parser::values::has_attr_call(value) {
        return zero_css_parser::values::attr_calls_valid(value);
    }
    // CSS Values 5 §ident：ident() 替换函数形——外壳文法（全值形
    // `ident( <declaration-value> )`：平衡定位 + 顶层逗号/块禁）valid →
    // 延迟 compute 期求值后裁决（resolve_var 站 ident 替换 → apply oracle
    // 消费，同 attr()/inherit() 提前放行口径）；实参位文法
    //（<ident-arg>+，`ident(5px)`）compute 期裁决（求值失败 → IACVT unset
    //——ident-function-substitution「not <ident-arg>+」unset 钉面）。部分值
    // 形（`10px ident(...)`）不落本门（ident_call_outer_args 全值形限定）
    // → 下方 apply oracle 既有拒收（FIXME(k279+): 部分形语料空，扩面挂账）。
    // <https://drafts.csswg.org/css-values-5/#ident>
    if let Some(inner) = crate::property::ident::ident_call_outer_args(value) {
        return crate::property::ident::ident_declaration_value_valid(inner);
    }
    // CSS Values 5 §if-notation：if() 替换函数形——k273 窄门：仅当值内出现
    // revert 族关键字（revert/revert-layer/revert-rule）时级联放行（4.76 站
    // 求值、产物交 4.77 站按消费声明重选，[`kw_subst_cutoff_select`] 候选探测
    // 同经本臂）；无 revert 关键字的 if() 常规属性声明维持现行为（apply
    // oracle 拒 raw 形 → 级联丢）——attr-security-if 页 17P 空洞 skip 与
    // if-supports-quirks 判定赖此窄域（FIXME(k154+)：全值域放开挂账）。
    // 只拦此前落到尾部 apply oracle 的 raw if() 形：含 inherit()/random() 调用
    // 的 if() 交下方既有臂原序处置（k247 zwif 凭据链赖 inherit 臂放行进 4.76
    //——k247_pipeline_inherit_within_if 首跑回归实证）。
    // <https://drafts.csswg.org/css-values-5/#if-notation>
    if crate::if_function::has_if_call(value)
        && !crate::contains_inherit_call(value)
        && !decl_value_has_random_word(value)
    {
        return crate::contains_revert_family_keyword(value);
    }
    // CSS Values 5 §inherit-notation：inherit() 替换函数形——真调用文法 valid
    //（空参/首实参 custom-property-name[+fallback]）→ 延迟 compute 期父表替换
    // 后裁决（4.45 步；同 attr() 提前放行口径——查值依赖父元素 custom 表，
    // 级联面不可判定）；文法 invalid → 级联丢（写面 validate_decl_value
    // inherit 文法门同口径收口）。custom 声明值已由上方 -- 豁免臂放行。
    // <https://drafts.csswg.org/css-values-5/#inherit-notation>
    if crate::contains_inherit_call(value) {
        return crate::inherit_call_args_valid(&value.to_ascii_lowercase());
    }
    // CSS Values 5 §9 random()/random-item()：raw 形 apply oracle 拒（求值函数
    // 未接线 apply）——哨兵上下文播种替换后按替换文本裁决。哨兵 seed 无关
    // （合法性判定不依赖真值，apply-on-dummy 同口径）；% 叶 fixed-echo 保留形
    // compute 期求值（写面文法门已验），替换文本仍含保留形 → 放行。
    // <https://drafts.csswg.org/css-values-5/#random-evaluating>
    // k108 unresolvable 刀（css-values-5 §random＋css-anchor-position-1）：random()
    // 实参含 anchor-size( 调用——计算期方可解函数（静态定位元素不可解），级联期
    // 文法 valid 但可解性不可判 → 文法放行 defer compute 面；compute 期真 ctx
    // 替换 None → 级联保原文 → apply 拒 raw 函数形 → IACVT 属性回 initial
    //（观测通道既有＝姐妹页 random-item-unresolvable K1 rewrite 钉形）。
    // https://drafts.csswg.org/css-anchor-position-1/#anchor-size-fn
    if decl_value_has_random_word(value) && value.to_ascii_lowercase().contains("anchor-size(") {
        return true;
    }
    if decl_value_has_random_word(value) {
        match zero_css_parser::values::substitute_random_values(
            value,
            property,
            &zero_css_parser::values::RandomEvalContext::SENTINEL,
        ) {
            // 文法/fail-closed → 无效（与 raw apply 拒同观测）。
            None => return false,
            // 有替换 → 按替换文本裁决。
            Some(std::borrow::Cow::Owned(t)) => {
                let t = t.trim();
                if !t.contains("random(fixed ") {
                    // 全数值替换 → 按替换文本 apply 裁决。
                    return apply_property_value_with_quirks(dummy, property, t, quirks, false, Some((1, 1)));
                }
                // % fixed-echo 保留形 → 放行（compute 期播种求值承担）。
                return true;
            }
            // 无真调用（词假阳——字符串字面/长 ident）→ 原文 apply。
            Some(std::borrow::Cow::Borrowed(_)) => {}
        }
    }
    // 有效性检查（apply-on-dummy）：color-scheme 合法性不依赖 prefers，传 light=false。
    // sibling 哨兵 (1,1)：cascade 合法性与兄弟序无关（winner 字符串缓存兄弟序
    // 无关——真实 apply 在 inheritance 每元素缓存外重跑）；序数敏感的范围门属性
    //（font-weight 100-900 等）存在哨兵假阳局限（在册）。
    // k253：容器基环境位哨兵——cq 叶求值依赖链上容器尺寸（css-contain-3
    // §container-lengths），级联面无祖先 style 上下文不可判定；哨兵 Some(100)
    // 只裁文法/型别可解析性（探测值非真值），真值由真实 apply 面元素
    // container_inline_size 承担——无容器页 cq 叶仍拒式 IACVT 同观测。同
    // random k108「级联面不可判定 → 文法放行 defer compute 面」口径。块轴
    // cqh/cqb 无哨兵（container_height 本轮窄口径不穿，探测面维持拒式）。
    dummy.container_inline_size = Some(100.0);
    apply_property_value_with_quirks(dummy, property, value, quirks, false, Some((1, 1)))
}

/// 值含 random 函数词（ASCII 大小写不敏感词级粗扫——精确识别在替换器内；
/// 词假阳无害，替换器按词边界+括号配对甄别）。
fn decl_value_has_random_word(value: &str) -> bool {
    value.as_bytes().windows(6).any(|w| w.eq_ignore_ascii_case(b"random"))
}

/// 是否为 CSS-wide 关键字（合法，但非 apply 直接解析，由 inheritance/compute 处理）。
/// k272：`revert-rule` 入列（css-cascade-5 §7.3.6 cascade-dependent keyword，
/// 全属性合法）——级联合法门放行后由 4.53 站按规则粒度截止重选消费。
pub(crate) fn is_css_wide_keyword(value: &str) -> bool {
    let v = value.trim();
    v.eq_ignore_ascii_case("inherit")
        || v.eq_ignore_ascii_case("initial")
        || v.eq_ignore_ascii_case("unset")
        || v.eq_ignore_ascii_case("revert")
        || v.eq_ignore_ascii_case("revert-layer")
        || v.eq_ignore_ascii_case("revert-rule")
}

/// 值是否为 `revert-rule` 关键字（k272 旁表登记触发条件）。
fn is_revert_rule_value(value: &str) -> bool {
    value.trim().eq_ignore_ascii_case("revert-rule")
}

/// 从样式表中收集所有匹配的声明。
///
/// 返回一组带有级联信息的声明。
pub fn collect_declarations<'a>(
    declarations: &[(&'a str, &'a str, bool)], // (property, value, important)
    origin: Origin,
    layer_index: Option<usize>,
    specificity: (u32, u32, u32),
    base_position: usize,
) -> Vec<CascadedDeclaration<'a>> {
    declarations
        .iter()
        .enumerate()
        .map(|(i, (property, value, important))| CascadedDeclaration {
            property,
            value,
            order: CascadeOrder::new(origin, layer_index, specificity, base_position + i, *important),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 刀 k380：subgrid 声明不入 typed 级联竞争、旁表捕获入 `@subgrid-` 伪键——
    /// subgrid-baseline-011 域 cascade-fallthrough 模拟钉：高优先级 `subgrid`
    /// 声明在场时，低优先级 track-list 声明照常胜出 typed 槽（base 世界级联回落
    /// 同构），subgrid 值仅经伪键走 gCS resolved 侧槽通道。
    #[test]
    fn k380_subgrid_decl_excluded_from_typed_contest_side_slot_pseudo_key() {
        // ① 高优先级 subgrid ＋ 低优先级 track-list：typed 胜者＝track-list、伪键＝subgrid。
        let lower = CascadeOrder::new(Origin::Author, None, (0, 0, 1), 0, false);
        let higher = CascadeOrder::new(Origin::Author, None, (0, 0, 2), 1, false);
        let decls = vec![
            CascadedDeclaration {
                property: "grid-template-columns",
                value: "repeat(2, auto)",
                order: lower,
            },
            CascadedDeclaration {
                property: "grid-template-columns",
                value: "subgrid",
                order: higher,
            },
        ];
        let result = cascade(decls, false);
        assert_eq!(
            result.get("grid-template-columns"),
            Some(&"repeat(2, auto)".to_string())
        );
        assert_eq!(
            result.get("@subgrid-grid-template-columns"),
            Some(&"subgrid".to_string())
        );

        // ② 仅 subgrid 声明：typed 槽无级联值（落 initial）、伪键在场。
        let order = CascadeOrder::new(Origin::Author, None, (0, 0, 1), 0, false);
        let decls2 = vec![CascadedDeclaration {
            property: "grid-template-rows",
            value: "subgrid [a]",
            order,
        }];
        let result2 = cascade(decls2, false);
        assert_eq!(result2.get("grid-template-rows"), None);
        assert_eq!(
            result2.get("@subgrid-grid-template-rows"),
            Some(&"subgrid [a]".to_string())
        );

        // ③ 畸形 subgrid 形：旁表同样弃置（零伪键）。
        let decls3 = vec![CascadedDeclaration {
            property: "grid-template-columns",
            value: "subgrid 100px",
            order: CascadeOrder::new(Origin::Author, None, (0, 0, 1), 0, false),
        }];
        let result3 = cascade(decls3, false);
        assert_eq!(result3.get("grid-template-columns"), None);
        assert_eq!(result3.get("@subgrid-grid-template-columns"), None);
    }

    /// R3791：legacy `-webkit-box` display 块化。legacy clamp 上下文（display:-webkit-box
    /// 加 -webkit-box-orient:vertical 加 -webkit-line-clamp）中 display 声明改写为真实值
    /// （-webkit-box 映射 block、-webkit-inline-box 映射 inline-block），使未知元素（used
    /// display 回退 initial inline）块化，R3776 inline clamp 排除不再命中。driving:
    /// webkit-line-clamp-049（`<clamp>` 元素 5 行全显应 4 行加省略号）。
    #[test]
    fn r3791_legacy_webkit_box_blockifies_display() {
        let order = CascadeOrder::new(Origin::Author, None, (0, 0, 1), 0, false);
        let decls = vec![
            CascadedDeclaration {
                property: "display",
                value: "-webkit-box",
                order: order.clone(),
            },
            CascadedDeclaration {
                property: "-webkit-box-orient",
                value: "vertical",
                order: order.clone(),
            },
            CascadedDeclaration {
                property: "-webkit-line-clamp",
                value: "4",
                order: order.clone(),
            },
        ];
        let result = cascade(decls, false);
        // -webkit-box 无 DisplayValue（原被丢），块化后 display=block 入结果。
        assert_eq!(result.get("display"), Some(&"block".to_string()));
        // clamp 声明经门控合并进入标准槽位。
        assert_eq!(result.get("line-clamp"), Some(&"4".to_string()));
    }

    /// k117（css-mixins-1 §apply-rule）：`@apply` 原文条目（property="@apply"——
    /// css-parser CSSOM cssText 读回门载体）级联跳过——非样式声明，语句形
    /// `--m1` 与块形 `--m2 { color: green; }`（值含花括号）双形皆不入级联槽；
    /// 同规则真实声明照常求值。
    #[test]
    fn k117_apply_entry_skipped_in_cascade() {
        let order = CascadeOrder::new(Origin::Author, None, (0, 0, 1), 0, false);
        let decls = vec![
            CascadedDeclaration {
                property: "color",
                value: "red",
                order: order.clone(),
            },
            CascadedDeclaration {
                property: "@apply",
                value: "--m1",
                order: order.clone(),
            },
            CascadedDeclaration {
                property: "@apply",
                value: "--m2 { color: green; }",
                order: order.clone(),
            },
        ];
        let result = cascade(decls, false);
        assert_eq!(result.get("color"), Some(&"red".to_string()));
        assert_eq!(result.len(), 1, "@apply 条目双形皆不得入级联槽：{:?}", result);
    }

    /// R3791：-webkit-inline-box 块化为 inline-block；作者显式 display 声明（更高优先级）
    /// 不被覆盖。
    #[test]
    fn r3791_legacy_webkit_inline_box_and_author_display_priority() {
        let order = CascadeOrder::new(Origin::Author, None, (0, 0, 1), 0, false);
        // ① inline-box → inline-block
        let decls = vec![
            CascadedDeclaration {
                property: "display",
                value: "-webkit-inline-box",
                order: order.clone(),
            },
            CascadedDeclaration {
                property: "-webkit-box-orient",
                value: "vertical",
                order: order.clone(),
            },
            CascadedDeclaration {
                property: "-webkit-line-clamp",
                value: "3",
                order: order.clone(),
            },
        ];
        let result = cascade(decls, false);
        assert_eq!(result.get("display"), Some(&"inline-block".to_string()));

        // ② 同槽更后声明的普通 display（flex，position 1 > 0）胜——作者显式值不被块化覆盖。
        let later = CascadeOrder::new(Origin::Author, None, (0, 0, 1), 1, false);
        let decls2 = vec![
            CascadedDeclaration {
                property: "display",
                value: "-webkit-box",
                order: order.clone(),
            },
            CascadedDeclaration {
                property: "display",
                value: "flex",
                order: later,
            },
            CascadedDeclaration {
                property: "-webkit-box-orient",
                value: "vertical",
                order: order.clone(),
            },
            CascadedDeclaration {
                property: "-webkit-line-clamp",
                value: "3",
                order,
            },
        ];
        let result2 = cascade(decls2, false);
        assert_eq!(result2.get("display"), Some(&"flex".to_string()));
    }

    #[test]
    fn test_cascade_origin_priority_normal() {
        // normal: author > user > user-agent
        let ua = CascadeOrder::new(Origin::UserAgent, None, (0, 0, 0), 0, false);
        let user = CascadeOrder::new(Origin::User, None, (0, 0, 0), 0, false);
        let author = CascadeOrder::new(Origin::Author, None, (0, 0, 0), 0, false);

        assert!(author > user);
        assert!(user > ua);
        assert!(author > ua);
    }

    #[test]
    fn test_canonical_property_name_word_wrap_alias() {
        // CSS Text 3 §5.3：word-wrap 是 overflow-wrap 的遗留别名，须规范化为同一属性。
        assert_eq!(canonical_property_name("word-wrap"), "overflow-wrap");
        // 非别名属性原样返回。
        assert_eq!(canonical_property_name("overflow-wrap"), "overflow-wrap");
        assert_eq!(canonical_property_name("color"), "color");
        assert_eq!(canonical_property_name("font-size"), "font-size");
    }

    #[test]
    fn test_cascade_normalizes_word_wrap_to_overflow_wrap() {
        // word-wrap 声明经 cascade() 后须以标准名 overflow-wrap 出现在结果中，
        // 而非作为独立键 word-wrap（否则会被继承逻辑当「未声明」用父值覆盖——见 canonical_property_name 注释）。
        let decls = vec![CascadedDeclaration {
            property: "word-wrap",
            value: "break-word",
            order: CascadeOrder::new(Origin::Author, None, (0, 0, 1), 0, false),
        }];
        let result = cascade(decls, false);
        // 标准名存在，别名名不存在。
        assert_eq!(result.get("overflow-wrap"), Some(&"break-word".to_string()));
        assert!(!result.contains_key("word-wrap"));
    }

    #[test]
    fn test_cascade_word_wrap_and_overflow_wrap_share_slot() {
        // word-wrap 与 overflow-wrap 是同一属性：同优先级下后声明者胜，而非两个独立键各取其值。
        let decls = vec![
            CascadedDeclaration {
                property: "overflow-wrap",
                value: "normal",
                order: CascadeOrder::new(Origin::Author, None, (0, 0, 1), 0, false),
            },
            CascadedDeclaration {
                property: "word-wrap",
                value: "break-word",
                order: CascadeOrder::new(Origin::Author, None, (0, 0, 1), 1, false),
            },
        ];
        let result = cascade(decls, false);
        // 同一槽位：后声明的 word-wrap:break-word 胜出。
        assert_eq!(result.get("overflow-wrap"), Some(&"break-word".to_string()));
        assert!(!result.contains_key("word-wrap"));
    }

    /// R5128：sizing 族不再在级联 canonical 化（默认 ZW_LOGICAL_SIZE 开）——logical 名
    /// 保持独立槽位，由继承完成后的 R4448/R4449 延迟臂按元素最终 writing-mode 映射物理
    /// 槽位（旧 canonical 化把映射钉死 horizontal-tb，垂直模式错轴）。kill-switch 路径
    /// （ZW_LOGICAL_SIZE=0 → canonical 化回落）进程内 env 惰性缓存不可翻转，由 corpus
    /// 端到端把守。
    #[test]
    fn test_canonical_logical_size_aliases() {
        // 默认（延迟臂关闭）canonical 化为物理名；ZW_LOGICAL_SIZE=1 时原样返回，
        // 由 R4448/R4449 延迟臂映射。
        assert_eq!(canonical_property_name("inline-size"), "width");
        assert_eq!(canonical_property_name("block-size"), "height");
        assert_eq!(canonical_property_name("min-inline-size"), "min-width");
        assert_eq!(canonical_property_name("min-block-size"), "min-height");
        assert_eq!(canonical_property_name("max-inline-size"), "max-width");
        assert_eq!(canonical_property_name("max-block-size"), "max-height");
        // 物理名原样返回（已 canonical）。
        assert_eq!(canonical_property_name("width"), "width");
        assert_eq!(canonical_property_name("height"), "height");
    }

    /// R2919：vendor 前缀 longhand 别名 canonical 化（legacy static web 兼容，DC-13 Tier 1）。
    /// `-webkit-` 前缀属性值语法与标准完全一致的 1:1 longhand 别名规范化为标准名，使其经
    /// cascade 正常应用（否则 apply 无匹配槽位静默 no-op）。driving：2010s 老式静态页面用
    /// `-webkit-user-select`/`-webkit-appearance`/`-webkit-box-shadow`/`-webkit-background-size`。
    #[test]
    fn test_canonical_webkit_vendor_aliases() {
        // 4 个安全 1:1 longhand 别名 → 标准名。
        assert_eq!(canonical_property_name("-webkit-user-select"), "user-select");
        assert_eq!(canonical_property_name("-webkit-appearance"), "appearance");
        assert_eq!(canonical_property_name("-webkit-box-shadow"), "box-shadow");
        assert_eq!(canonical_property_name("-webkit-background-size"), "background-size");
        // R2920：3D Transforms 簇（值语法与标准一致，均为 longhand）。
        assert_eq!(canonical_property_name("-webkit-transform"), "transform");
        assert_eq!(canonical_property_name("-webkit-transform-origin"), "transform-origin");
        assert_eq!(canonical_property_name("-webkit-transform-style"), "transform-style");
        assert_eq!(
            canonical_property_name("-webkit-backface-visibility"),
            "backface-visibility"
        );
        assert_eq!(canonical_property_name("-webkit-perspective"), "perspective");
        assert_eq!(
            canonical_property_name("-webkit-perspective-origin"),
            "perspective-origin"
        );
        // 标准名原样返回（已 canonical）。
        assert_eq!(canonical_property_name("user-select"), "user-select");
        assert_eq!(canonical_property_name("box-shadow"), "box-shadow");
        // 非安全别名（值语法/语义与标准不同）不规范化——保持 no-op，避免值解析失败。
        assert_eq!(
            canonical_property_name("-webkit-background-clip"),
            "-webkit-background-clip"
        );
        assert_eq!(
            canonical_property_name("-webkit-text-fill-color"),
            "-webkit-text-fill-color"
        );
        // 未列入的任意 vendor 前缀属性原样返回。
        assert_eq!(canonical_property_name("-webkit-foo"), "-webkit-foo");
    }

    /// R2919：`-webkit-` 别名经 cascade 后须以标准名出现在结果中（而非作为独立键被继承逻辑
    /// 当「未声明」覆盖——见 canonical_property_name 注释）。
    #[test]
    fn test_cascade_normalizes_webkit_alias_to_standard() {
        let decls = vec![CascadedDeclaration {
            property: "-webkit-user-select",
            value: "none",
            order: CascadeOrder::new(Origin::Author, None, (0, 0, 1), 0, false),
        }];
        let result = cascade(decls, false);
        // 标准名存在，别名名不存在。
        assert_eq!(result.get("user-select"), Some(&"none".to_string()));
        assert!(!result.contains_key("-webkit-user-select"));
    }

    /// R2919：`-webkit-` 别名与标准名共享同一 canonical 槽位——同优先级下后声明者胜，
    /// 而非两个独立键各取其值（与 word-wrap/overflow-wrap 同语义）。
    #[test]
    fn test_cascade_webkit_alias_shares_slot_with_standard() {
        let decls = vec![
            CascadedDeclaration {
                property: "box-shadow",
                value: "none",
                order: CascadeOrder::new(Origin::Author, None, (0, 0, 1), 0, false),
            },
            CascadedDeclaration {
                property: "-webkit-box-shadow",
                value: "1px 1px red",
                order: CascadeOrder::new(Origin::Author, None, (0, 0, 1), 1, false),
            },
        ];
        let result = cascade(decls, false);
        // 同一槽位：后声明的 -webkit-box-shadow 胜出。
        assert_eq!(result.get("box-shadow"), Some(&"1px 1px red".to_string()));
        assert!(!result.contains_key("-webkit-box-shadow"));
    }

    /// k108 刀池 alias 刀（css-animations-1 legacy alias）：-webkit-animation-delay
    /// canonical 化为 animation-delay——同槽位竞争＋random() 种子键取 canonical 名
    ///（css-values-5 §random 别名共享 unprefixed 名缓存键，别名形与标准形计算值恒等）。
    #[test]
    fn test_cascade_webkit_animation_delay_alias_shares_slot() {
        assert_eq!(canonical_property_name("-webkit-animation-delay"), "animation-delay");
        let decls = vec![
            CascadedDeclaration {
                property: "-webkit-animation-delay",
                value: "1s",
                order: CascadeOrder::new(Origin::Author, None, (0, 0, 1), 0, false),
            },
            CascadedDeclaration {
                property: "animation-delay",
                value: "2s",
                order: CascadeOrder::new(Origin::Author, None, (0, 0, 1), 1, false),
            },
        ];
        let result = cascade(decls, false);
        // 同一槽位：后声明的标准名胜出（终值确定，非 HashMap 序硬币翻转）。
        assert_eq!(result.get("animation-delay"), Some(&"2s".to_string()));
        assert!(!result.contains_key("-webkit-animation-delay"));
    }

    /// k108 刀池 unresolvable 刀 defer 钉：random() 实参含 anchor-size( 计算期
    /// 方可解函数——级联合法性门文法放行（SENTINEL 哨兵不可判可解性，None 误
    /// 丢弃＝早前声明胜≠spec IACVT 回落 initial）。min/max 两形＋无 anchor-size
    /// 对照零漂移。
    #[test]
    fn test_cascade_anchor_size_random_deferred() {
        let mut dummy = ComputedStyle::default();
        assert!(is_cascade_value_valid(
            "width",
            "random(0px, anchor-size(width), 100px)",
            false,
            &mut dummy
        ));
        assert!(is_cascade_value_valid(
            "width",
            "random(anchor-size(width), 100px, 1px)",
            false,
            &mut dummy
        ));
        // 对照（SENTINEL 可解形走原通道照常裁决）。
        assert!(is_cascade_value_valid("width", "random(10px, 20px)", false, &mut dummy));
    }

    /// R2499：logical 与 physical 尺寸属性共享同一 canonical 槽位 → 按 specificity 竞争，
    /// 而非各占独立槽位双双应用（致 specificity 丢失、终值由 apply/HashMap 序决定）。
    /// driving: css-logical/cascading-001（class inline-size:100px vs ID width:10px → ID 须胜）。
    /// R5128 延迟臂开启（ZW_LOGICAL_SIZE=1）时键分离、由 CascadeOrder 消解，见
    /// `logical_size_deferred_enabled` 文档。
    #[test]
    fn test_cascade_logical_and_physical_size_share_slot() {
        // class（specificity 0,1,0）inline-size:100px vs ID（1,0,0）width:10px → ID 胜。
        let decls = vec![
            CascadedDeclaration {
                property: "inline-size",
                value: "100px",
                order: CascadeOrder::new(Origin::Author, None, (0, 1, 0), 0, false),
            },
            CascadedDeclaration {
                property: "width",
                value: "10px",
                order: CascadeOrder::new(Origin::Author, None, (1, 0, 0), 1, false),
            },
        ];
        let result = cascade(decls, false);
        // canonical "width" 槽位 = ID 的 10px；无残留 "inline-size" 键。
        assert_eq!(
            result.get("width"),
            Some(&"10px".to_string()),
            "ID width:10px must win over class inline-size:100px (logical+physical compete by specificity)"
        );
        assert!(!result.contains_key("inline-size"));

        // 反向：class width:10px vs ID inline-size:100px → ID inline-size 胜（canonical width=100px）。
        let decls_rev = vec![
            CascadedDeclaration {
                property: "width",
                value: "10px",
                order: CascadeOrder::new(Origin::Author, None, (0, 1, 0), 0, false),
            },
            CascadedDeclaration {
                property: "inline-size",
                value: "100px",
                order: CascadeOrder::new(Origin::Author, None, (1, 0, 0), 1, false),
            },
        ];
        let result_rev = cascade(decls_rev, false);
        assert_eq!(
            result_rev.get("width"),
            Some(&"100px".to_string()),
            "ID inline-size:100px must win over class width:10px"
        );
        assert!(!result_rev.contains_key("inline-size"));
    }

    /// R2386：`all` 简写展开为 CSS-wide 关键字——`all: initial` 把 color 重置为 initial。
    #[test]
    fn test_all_shorthand_initial_resets_color() {
        let decls = vec![CascadedDeclaration {
            property: "all",
            value: "initial",
            order: CascadeOrder::new(Origin::Author, None, (0, 0, 1), 0, false),
        }];
        let result = cascade(decls, false);
        assert_eq!(result.get("color"), Some(&"initial".to_string()));
        assert_eq!(result.get("display"), Some(&"initial".to_string()));
    }

    /// R2386：`all` 接受全部 CSS-wide 关键字（inherit/unset/revert/revert-layer）。
    #[test]
    fn test_all_shorthand_accepts_all_wide_keywords() {
        for kw in ["inherit", "unset", "revert", "revert-layer", "INITIAL"] {
            let decls = vec![CascadedDeclaration {
                property: "all",
                value: kw,
                order: CascadeOrder::new(Origin::Author, None, (0, 0, 1), 0, false),
            }];
            let result = cascade(decls, false);
            assert_eq!(
                result.get("color").map(String::as_str),
                Some(kw),
                "all: {kw} 应展开为 color:{kw}"
            );
        }
    }

    /// R2386：`all` 不重置 `direction` / `unicode-bidi`（CSS All 1 §3 排除项）。
    #[test]
    fn test_all_shorthand_excludes_direction_and_unicode_bidi() {
        let decls = vec![CascadedDeclaration {
            property: "all",
            value: "initial",
            order: CascadeOrder::new(Origin::Author, None, (0, 0, 1), 0, false),
        }];
        let result = cascade(decls, false);
        assert!(
            !result.contains_key("direction"),
            "all 不应重置 direction（CSS All 1 §3 排除）"
        );
        assert!(
            !result.contains_key("unicode-bidi"),
            "all 不应重置 unicode-bidi（CSS All 1 §3 排除）"
        );
    }

    /// R2386：同规则内 longhand 后于 `all` 声明则胜出（source order 更大）。
    #[test]
    fn test_all_shorthand_longhand_after_all_wins() {
        // `all: initial; color: red;` — color(i=1) order > all(i=0) order → color:red 胜。
        let decls = vec![
            CascadedDeclaration {
                property: "all",
                value: "initial",
                order: CascadeOrder::new(Origin::Author, None, (0, 0, 1), 0, false),
            },
            CascadedDeclaration {
                property: "color",
                value: "red",
                order: CascadeOrder::new(Origin::Author, None, (0, 0, 1), 1, false),
            },
        ];
        let result = cascade(decls, false);
        assert_eq!(result.get("color"), Some(&"red".to_string()));
        // 其余属性仍被 all 重置。
        assert_eq!(result.get("display"), Some(&"initial".to_string()));
    }

    /// R2386：同规则内 longhand 先于 `all` 声明则被 `all` 覆盖。
    #[test]
    fn test_all_shorthand_longhand_before_all_loses() {
        // `color: red; all: initial;` — all(i=1) order > color(i=0) order → color:initial 胜。
        let decls = vec![
            CascadedDeclaration {
                property: "color",
                value: "red",
                order: CascadeOrder::new(Origin::Author, None, (0, 0, 1), 0, false),
            },
            CascadedDeclaration {
                property: "all",
                value: "initial",
                order: CascadeOrder::new(Origin::Author, None, (0, 0, 1), 1, false),
            },
        ];
        let result = cascade(decls, false);
        assert_eq!(
            result.get("color"),
            Some(&"initial".to_string()),
            "all 在 color 之后声明应覆盖 color"
        );
    }

    /// R2386：`all` 非 CSS-wide 关键字值（如 `all: red`）按规范忽略，不展开、不影响任何属性。
    #[test]
    fn test_all_shorthand_non_keyword_value_ignored() {
        let decls = vec![CascadedDeclaration {
            property: "all",
            value: "red",
            order: CascadeOrder::new(Origin::Author, None, (0, 0, 1), 0, false),
        }];
        let result = cascade(decls, false);
        // 非 keyword 的 all 被丢，无任何属性被设置。
        assert!(result.get("color").is_none());
        assert!(result.get("display").is_none());
    }

    /// R2386：端到端——父 color:red，子 `all: initial` 经 inheritance 解析为初始黑。
    #[test]
    fn test_all_shorthand_end_to_end_initial_resets_inherited_color() {
        use crate::inheritance::compute_inherited_style;
        use crate::property::ComputedStyle;
        use zero_css_parser::values::ColorValue;

        let mut parent = ComputedStyle::default();
        parent.color = ColorValue::Rgba(255, 0, 0, 255); // red

        let mut cascaded = std::collections::HashMap::new();
        cascaded.insert("color".to_string(), "initial".to_string());
        cascaded.insert("display".to_string(), "initial".to_string());

        let child = compute_inherited_style(Some(&parent), &cascaded);
        assert_eq!(child.color, ColorValue::Rgba(0, 0, 0, 255)); // initial = black
        assert_eq!(child.display, zero_css_parser::values::DisplayValue::Inline);
    }

    /// R2386：`revert-layer` 作为 longhand 值不再被 cascade 丢弃（latent fix：is_css_wide_keyword 补 revert-layer）。
    #[test]
    fn test_revert_layer_longhand_not_dropped_at_cascade() {
        let decls = vec![CascadedDeclaration {
            property: "color",
            value: "revert-layer",
            order: CascadeOrder::new(Origin::Author, None, (0, 0, 1), 0, false),
        }];
        let result = cascade(decls, false);
        assert_eq!(
            result.get("color"),
            Some(&"revert-layer".to_string()),
            "revert-layer longhand 应通过 cascade（此前 is_css_wide_keyword 漏列被丢）"
        );
    }

    /// R2388：`revert-layer` 回退到更低优先级层的值——两个 @layer，高层 revert-layer
    /// 应回退到低层的 concrete 值（driving: revert-layer-001 green 而非 red）。
    #[test]
    fn test_revert_layer_falls_back_to_lower_layer() {
        // layer 0（低优先级）：green；layer 1（高优先级）：revert-layer → 应取 layer 0 的 green。
        let decls = vec![
            CascadedDeclaration {
                property: "background-color",
                value: "green",
                order: CascadeOrder::new(Origin::Author, Some(0), (1, 0, 0), 0, false),
            },
            CascadedDeclaration {
                property: "background-color",
                value: "revert-layer",
                order: CascadeOrder::new(Origin::Author, Some(1), (1, 0, 0), 1, false),
            },
        ];
        let result = cascade(decls, false);
        assert_eq!(
            result.get("background-color"),
            Some(&"green".to_string()),
            "revert-layer 应回退到更低优先级层的 green"
        );
    }

    /// R2388：高层 tier 为 concrete 值时不回退（revert-layer 仅当胜出声明本身是 revert-layer 才触发）。
    #[test]
    fn test_revert_layer_not_triggered_when_higher_layer_concrete() {
        let decls = vec![
            CascadedDeclaration {
                property: "background-color",
                value: "green",
                order: CascadeOrder::new(Origin::Author, Some(0), (1, 0, 0), 0, false),
            },
            CascadedDeclaration {
                property: "background-color",
                value: "red",
                order: CascadeOrder::new(Origin::Author, Some(1), (1, 0, 0), 1, false),
            },
        ];
        let result = cascade(decls, false);
        assert_eq!(result.get("background-color"), Some(&"red".to_string()));
    }

    /// R5991（k317）：`all: revert-layer` 逻辑孪生（inline-size）截止无更低声明时
    /// **不入级联结果**——保留关键字经 inheritance ≈unset→initial 立即写物理槽，
    /// 会按胜者 map 迭代序覆写 width 槽的 L1 Concrete 胜者（revert-layer-003
    /// per-render 硬币根因：同槽双写 w 100/784 翻面）。跳过＝as-if-not-declared，
    /// 物理 Concrete 胜者存活（修复前 inline-size 以 "revert-layer" 关键字入结果，
    /// 本钉在旧代码上红）。注意：逻辑名桶只经 `all` 展开直插路径产生（authored
    /// inline-size 默认被 canonical_property_name 折入 width，ZW_LOGICAL_SIZE 未设），
    /// 故本钉走 `all` 声明驱动展开——显式属性声明形不可能经公共入口构造逻辑桶。
    /// 关键字保留面（非逻辑属性照旧插入）由 R2386 钉守护；Concrete 截止命中照常
    /// 插入由 R2388 钉守护（skip 臂仅 winner.is_none() 形）。
    #[test]
    fn test_revert_layer_retained_keyword_logical_alias_skipped() {
        let decls = vec![
            // L1：`all: revert-layer`（展开为 width/inline-size 等同 order 虚拟声明）
            CascadedDeclaration {
                property: "all",
                value: "revert-layer",
                order: CascadeOrder::new(Origin::Author, Some(1), (1, 0, 0), 2, false),
            },
            // L0：width:100px（width 截止回退命中 → Concrete 胜者）
            CascadedDeclaration {
                property: "width",
                value: "100px",
                order: CascadeOrder::new(Origin::Author, Some(0), (1, 0, 0), 0, false),
            },
        ];
        let result = cascade(decls, false);
        assert_eq!(
            result.get("width"),
            Some(&"100px".to_string()),
            "width 截止回退命中 L0 Concrete 胜者"
        );
        assert!(
            !result.contains_key("inline-size"),
            "inline-size 关键字保留（截止无更低声明）须跳过插入，不得经 ≈unset 覆写物理槽"
        );
    }

    /// R5189：普通 `revert` 回退整个 origin——author `display:revert` 应回退 UA
    /// `display:block`（revert-val-001 核心语义；div 的 UA display:block 由
    /// ua_default_display 以 UA origin 声明注入级联）。
    #[test]
    fn test_revert_falls_back_to_lower_origin() {
        let decls = vec![
            CascadedDeclaration {
                property: "display",
                value: "inline",
                order: CascadeOrder::new(Origin::Author, None, (1, 0, 0), 0, false),
            },
            CascadedDeclaration {
                property: "display",
                value: "revert",
                order: CascadeOrder::new(Origin::Author, None, (1, 0, 0), 1, false),
            },
            CascadedDeclaration {
                property: "display",
                value: "block",
                order: CascadeOrder::new(Origin::UserAgent, None, (0, 0, 1), 0, false),
            },
        ];
        let result = cascade(decls, false);
        assert_eq!(
            result.get("display"),
            Some(&"block".to_string()),
            "author display:revert 应回退到 UA display:block"
        );
    }

    /// R5189：revert 移除 author 全部上下文——layered author 声明也不得在回退后参与。
    #[test]
    fn test_revert_rolls_back_all_author_contexts() {
        let decls = vec![
            CascadedDeclaration {
                property: "color",
                value: "red",
                order: CascadeOrder::new(Origin::Author, Some(0), (1, 0, 0), 0, false),
            },
            CascadedDeclaration {
                property: "color",
                value: "revert",
                order: CascadeOrder::new(Origin::Author, None, (1, 0, 0), 1, false),
            },
            CascadedDeclaration {
                property: "color",
                value: "green",
                order: CascadeOrder::new(Origin::UserAgent, None, (0, 0, 1), 0, false),
            },
        ];
        let result = cascade(decls, false);
        assert_eq!(
            result.get("color"),
            Some(&"green".to_string()),
            "revert 后 author layered red 不参与，应取 UA green"
        );
    }

    /// R5189：无更低 origin 声明时保留 `revert` 关键字交 inheritance 解析
    ///（继承属性→父值、非继承属性→初始值；同 lone revert-layer 语义，R2386）。
    #[test]
    fn test_revert_without_lower_origin_keeps_keyword() {
        let decls = vec![CascadedDeclaration {
            property: "color",
            value: "revert",
            order: CascadeOrder::new(Origin::Author, None, (1, 0, 0), 0, false),
        }];
        let result = cascade(decls, false);
        assert_eq!(
            result.get("color"),
            Some(&"revert".to_string()),
            "无更低 origin 声明时 revert 关键字应通过 cascade"
        );
    }

    /// R5189：revert 非胜出声明时惰性——更高优先级 concrete 值照常胜出，不触发回退。
    #[test]
    fn test_revert_below_winner_is_inert() {
        let decls = vec![
            CascadedDeclaration {
                property: "display",
                value: "revert",
                order: CascadeOrder::new(Origin::Author, None, (1, 0, 0), 0, false),
            },
            CascadedDeclaration {
                property: "display",
                value: "inline",
                order: CascadeOrder::new(Origin::Author, None, (1, 0, 0), 1, false),
            },
            CascadedDeclaration {
                property: "display",
                value: "block",
                order: CascadeOrder::new(Origin::UserAgent, None, (0, 0, 1), 0, false),
            },
        ];
        let result = cascade(decls, false);
        assert_eq!(
            result.get("display"),
            Some(&"inline".to_string()),
            "revert 之下的声明惰性，author inline（source order 更大）应胜出"
        );
    }

    /// R2388：unlayered 声明优先级高于 layered——unlayered revert-layer 回退到 layered 值。
    #[test]
    fn test_revert_layer_unlayered_falls_to_layered() {
        let decls = vec![
            CascadedDeclaration {
                property: "color",
                value: "blue",
                order: CascadeOrder::new(Origin::Author, Some(0), (1, 0, 0), 0, false),
            },
            CascadedDeclaration {
                property: "color",
                value: "revert-layer",
                order: CascadeOrder::new(Origin::Author, None, (1, 0, 0), 1, false),
            },
        ];
        let result = cascade(decls, false);
        assert_eq!(
            result.get("color"),
            Some(&"blue".to_string()),
            "unlayered revert-layer 应回退到 layered 的 blue"
        );
    }

    /// R2388：revert-layer 无更低层可回退 → 保留 revert-layer 关键字交 inheritance 解析
    ///（≈unset；与无更低层时回退到上一 origin≈initial 等价，且不破坏 R2386 lone-revert-layer 语义）。
    #[test]
    fn test_revert_layer_no_lower_layer_kept_for_inheritance() {
        let decls = vec![CascadedDeclaration {
            property: "background-color",
            value: "revert-layer",
            order: CascadeOrder::new(Origin::Author, Some(0), (1, 0, 0), 0, false),
        }];
        let result = cascade(decls, false);
        assert_eq!(
            result.get("background-color"),
            Some(&"revert-layer".to_string()),
            "无更低层时保留 revert-layer 关键字交 inheritance"
        );
    }

    /// R2388：revert-layer 链式回退（高层 revert-layer → 中层 revert-layer → 低层 concrete）。
    #[test]
    fn test_revert_layer_chained() {
        let decls = vec![
            CascadedDeclaration {
                property: "color",
                value: "green",
                order: CascadeOrder::new(Origin::Author, Some(0), (1, 0, 0), 0, false),
            },
            CascadedDeclaration {
                property: "color",
                value: "revert-layer",
                order: CascadeOrder::new(Origin::Author, Some(1), (1, 0, 0), 1, false),
            },
            CascadedDeclaration {
                property: "color",
                value: "revert-layer",
                order: CascadeOrder::new(Origin::Author, Some(2), (1, 0, 0), 2, false),
            },
        ];
        let result = cascade(decls, false);
        assert_eq!(
            result.get("color"),
            Some(&"green".to_string()),
            "链式 revert-layer 应一路回退到最低层的 green"
        );
    }

    /// R2126：apply-on-dummy 合法性探测——非法值声明按未声明处理，较低优先级合法声明胜出。
    #[test]
    fn test_cascade_drops_invalid_value_lower_priority_wins() {
        // keywords-001 模式：`color: "red"`（string 值 apply 拒绝）应被丢，
        // 早先合法的 green 胜出（同特异性，后声明无效不影响早合法）。
        let decls = vec![
            CascadedDeclaration {
                property: "color",
                value: "green",
                order: CascadeOrder::new(Origin::Author, None, (0, 0, 1), 0, false),
            },
            CascadedDeclaration {
                property: "color",
                value: "\"red\"",
                order: CascadeOrder::new(Origin::Author, None, (0, 0, 1), 1, false),
            },
        ];
        let result = cascade(decls, false);
        assert_eq!(result.get("color"), Some(&"green".to_string()));
    }

    /// R2126：CSS-wide 关键字（inherit/initial/unset/revert）合法，须保留不丢。
    #[test]
    fn test_cascade_keeps_css_wide_keywords() {
        for kw in ["inherit", "initial", "unset", "revert", "INHERIT"] {
            let decls = vec![CascadedDeclaration {
                property: "max-width",
                value: kw,
                order: CascadeOrder::new(Origin::Author, None, (0, 0, 1), 0, false),
            }];
            let result = cascade(decls, false);
            assert_eq!(result.get("max-width"), Some(&kw.to_string()), "kw {kw} must be kept");
        }
    }

    /// R2126：var() 与自定义属性须保留（var() 后续解析；--foo 由 gather_custom_properties 处理）。
    #[test]
    fn test_cascade_keeps_var_and_custom_property() {
        let decls = vec![
            CascadedDeclaration {
                property: "color",
                value: "var(--c)",
                order: CascadeOrder::new(Origin::Author, None, (0, 0, 1), 0, false),
            },
            CascadedDeclaration {
                property: "--c",
                value: "red",
                order: CascadeOrder::new(Origin::Author, None, (0, 0, 1), 1, false),
            },
        ];
        let result = cascade(decls, false);
        assert_eq!(result.get("color"), Some(&"var(--c)".to_string()));
        assert_eq!(result.get("--c"), Some(&"red".to_string()));
    }

    #[test]
    fn test_cascade_origin_priority_important() {
        // important: user-agent > user > author (反转)
        let ua = CascadeOrder::new(Origin::UserAgent, None, (0, 0, 0), 0, true);
        let user = CascadeOrder::new(Origin::User, None, (0, 0, 0), 0, true);
        let author = CascadeOrder::new(Origin::Author, None, (0, 0, 0), 0, true);

        assert!(ua > user);
        assert!(user > author);
        assert!(ua > author);
    }

    #[test]
    fn test_cascade_important_beats_normal() {
        let normal = CascadeOrder::new(Origin::Author, None, (1, 0, 0), 0, false);
        let important = CascadeOrder::new(Origin::Author, None, (0, 0, 0), 0, true);

        assert!(important > normal);
    }

    #[test]
    fn test_cascade_specificity() {
        let low = CascadeOrder::new(Origin::Author, None, (0, 0, 1), 0, false);
        let high = CascadeOrder::new(Origin::Author, None, (1, 0, 0), 0, false);

        assert!(high > low);
    }

    #[test]
    fn test_cascade_position() {
        let early = CascadeOrder::new(Origin::Author, None, (0, 0, 1), 0, false);
        let late = CascadeOrder::new(Origin::Author, None, (0, 0, 1), 1, false);

        assert!(late > early);
    }

    #[test]
    fn test_cascade_unlayered_beats_layered() {
        let layered = CascadeOrder::new(Origin::Author, Some(0), (0, 0, 1), 0, false);
        let unlayered = CascadeOrder::new(Origin::Author, None, (0, 0, 1), 0, false);

        assert!(unlayered > layered);
    }

    #[test]
    fn test_cascade_later_layer_beats_earlier() {
        let early = CascadeOrder::new(Origin::Author, Some(0), (0, 0, 1), 0, false);
        let late = CascadeOrder::new(Origin::Author, Some(1), (0, 0, 1), 0, false);

        assert!(late > early);
    }

    // CSS Cascade 5 §6.4：important 分区层序反转——layered 胜 unlayered、早层胜晚层
    //（45 号 M3 layer-slotted-rule：unlayered red!important 不当压过 layered
    // green!important 致恒红）。
    #[test]
    fn test_cascade_important_layered_beats_unlayered() {
        let layered = CascadeOrder::new(Origin::Author, Some(0), (0, 0, 1), 0, true);
        let unlayered = CascadeOrder::new(Origin::Author, None, (0, 0, 1), 0, true);

        assert!(layered > unlayered);
    }

    #[test]
    fn test_cascade_important_earlier_layer_beats_later() {
        let early = CascadeOrder::new(Origin::Author, Some(0), (0, 0, 1), 0, true);
        let late = CascadeOrder::new(Origin::Author, Some(1), (0, 0, 1), 0, true);

        assert!(early > late);
    }

    #[test]
    fn test_cascade_important_style_attr_beats_layered() {
        // style 属性上下文不分 importance 恒最高（R4245 ctx_rank 语义）。
        let style_attr = {
            let mut o = CascadeOrder::new(Origin::Author, None, (0, 0, 1), 0, true);
            o.style_attribute = true;
            o
        };
        let layered = CascadeOrder::new(Origin::Author, Some(5), (1, 0, 0), 9, true);

        assert!(style_attr > layered);
    }

    #[test]
    fn test_cascade_basic() {
        let decls = vec![
            CascadedDeclaration {
                property: "color",
                value: "red",
                order: CascadeOrder::new(Origin::Author, None, (0, 0, 1), 0, false),
            },
            CascadedDeclaration {
                property: "color",
                value: "blue",
                order: CascadeOrder::new(Origin::Author, None, (0, 1, 0), 1, false),
            },
        ];

        let result = cascade(decls, false);
        assert_eq!(result.get("color"), Some(&"blue".to_string()));
    }

    #[test]
    fn test_cascade_skips_invalid_negative_with_valid_fallback() {
        // CSS §10.5：height 负值非法。height:1in; height:-1px 中 -1px 优先级更高但非法，
        // 应回退到合法的 1in（numbers-units-006 场景）。
        let decls = vec![
            CascadedDeclaration {
                property: "height",
                value: "1in",
                order: CascadeOrder::new(Origin::Author, None, (0, 0, 1), 1, false),
            },
            CascadedDeclaration {
                property: "height",
                value: "-1px",
                order: CascadeOrder::new(Origin::Author, None, (0, 0, 1), 2, false),
            },
        ];

        let result = cascade(decls, false);
        assert_eq!(result.get("height"), Some(&"1in".to_string()));
    }

    #[test]
    fn test_cascade_sole_negative_rejected_to_initial() {
        // 仅有负值声明时全为非法 → 属性不进入级联结果（回退到初始值 width→auto）。
        let decls = vec![CascadedDeclaration {
            property: "width",
            value: "-5px",
            order: CascadeOrder::new(Origin::Author, None, (0, 0, 1), 0, false),
        }];

        let result = cascade(decls, false);
        assert!(result.get("width").is_none());
    }

    #[test]
    fn test_cascade_negative_em_percent_rejected() {
        // em/%/ch 负长度同样非法（height-089 / max-width-089 / max-height-067 等）。
        let decls = vec![
            CascadedDeclaration {
                property: "max-width",
                value: "-10%",
                order: CascadeOrder::new(Origin::Author, None, (0, 0, 1), 0, false),
            },
            CascadedDeclaration {
                property: "padding-top",
                value: "-2em",
                order: CascadeOrder::new(Origin::Author, None, (0, 0, 1), 1, false),
            },
        ];

        let result = cascade(decls, false);
        assert!(result.get("max-width").is_none());
        assert!(result.get("padding-top").is_none());
    }

    #[test]
    fn test_cascade_negative_check_only_box_model() {
        // 非盒模型尺寸属性（如 margin-top 允许负值）不受影响。
        let decls = vec![CascadedDeclaration {
            property: "margin-top",
            value: "-5px",
            order: CascadeOrder::new(Origin::Author, None, (0, 0, 1), 0, false),
        }];

        let result = cascade(decls, false);
        assert_eq!(result.get("margin-top"), Some(&"-5px".to_string()));
    }

    #[test]
    fn test_cascade_skips_invalid_enum_with_valid_fallback() {
        // CSS error-handling：display 无效值（如 `flex inline-flex` 双值、`bogus`、
        // `flex extra junk` 尾部垃圾）整条声明丢弃，较低优先级合法声明胜出。
        // 驱动案 css-flexbox/flexbox_display：UA `display:block` (0,0,0) 应胜过作者
        // `display: flex inline-flex` (0,0,1) 的非法声明（旧实现重置为初值 inline）。
        let decls = vec![
            CascadedDeclaration {
                property: "display",
                value: "block",
                order: CascadeOrder::new(Origin::UserAgent, None, (0, 0, 0), 0, false),
            },
            CascadedDeclaration {
                property: "display",
                value: "flex inline-flex",
                order: CascadeOrder::new(Origin::Author, None, (0, 0, 1), 1, false),
            },
        ];
        let result = cascade(decls, false);
        assert_eq!(result.get("display"), Some(&"block".to_string()));
    }

    #[test]
    fn test_cascade_sole_invalid_enum_rejected_to_initial() {
        // 仅有非法 enum 声明 → 属性不进入级联结果（display 回退初值 inline）。
        let decls = vec![CascadedDeclaration {
            property: "display",
            value: "bogus",
            order: CascadeOrder::new(Origin::Author, None, (0, 0, 1), 0, false),
        }];
        let result = cascade(decls, false);
        assert!(result.get("display").is_none());
    }

    #[test]
    fn test_cascade_invalid_enum_variants_and_other_props() {
        // 有效值+尾部垃圾（`flex extra junk`）整条声明丢弃 → 回退 UA block。
        let decls = vec![
            CascadedDeclaration {
                property: "display",
                value: "block",
                order: CascadeOrder::new(Origin::UserAgent, None, (0, 0, 0), 0, false),
            },
            CascadedDeclaration {
                property: "display",
                value: "flex extra junk",
                order: CascadeOrder::new(Origin::Author, None, (0, 0, 1), 1, false),
            },
        ];
        assert_eq!(cascade(decls, false).get("display"), Some(&"block".to_string()));

        // 其它 enum 属性同理：position 无效值回退 UA static。
        let decls = vec![
            CascadedDeclaration {
                property: "position",
                value: "static",
                order: CascadeOrder::new(Origin::UserAgent, None, (0, 0, 0), 0, false),
            },
            CascadedDeclaration {
                property: "position",
                value: "definitely-not-a-position",
                order: CascadeOrder::new(Origin::Author, None, (0, 0, 1), 1, false),
            },
        ];
        assert_eq!(cascade(decls, false).get("position"), Some(&"static".to_string()));

        // 有效 enum 值不被误拒（display:flex、float:left、overflow:hidden 均保留）。
        let decls = vec![
            CascadedDeclaration {
                property: "display",
                value: "flex",
                order: CascadeOrder::new(Origin::Author, None, (0, 0, 1), 0, false),
            },
            CascadedDeclaration {
                property: "float",
                value: "left",
                order: CascadeOrder::new(Origin::Author, None, (0, 0, 1), 1, false),
            },
            CascadedDeclaration {
                property: "overflow-x",
                value: "hidden",
                order: CascadeOrder::new(Origin::Author, None, (0, 0, 1), 2, false),
            },
        ];
        let result = cascade(decls, false);
        assert_eq!(result.get("display"), Some(&"flex".to_string()));
        assert_eq!(result.get("float"), Some(&"left".to_string()));
        assert_eq!(result.get("overflow-x"), Some(&"hidden".to_string()));
    }

    #[test]
    fn test_cascade_multiple_properties() {
        let decls = vec![
            CascadedDeclaration {
                property: "color",
                value: "red",
                order: CascadeOrder::new(Origin::Author, None, (0, 0, 1), 0, false),
            },
            CascadedDeclaration {
                property: "display",
                value: "flex",
                order: CascadeOrder::new(Origin::Author, None, (0, 0, 1), 1, false),
            },
        ];

        let result = cascade(decls, false);
        assert_eq!(result.get("color"), Some(&"red".to_string()));
        assert_eq!(result.get("display"), Some(&"flex".to_string()));
    }

    #[test]
    fn test_cascade_important_wins_over_specificity() {
        let decls = vec![
            CascadedDeclaration {
                property: "color",
                value: "red",
                order: CascadeOrder::new(Origin::Author, None, (1, 0, 0), 0, true),
            },
            CascadedDeclaration {
                property: "color",
                value: "blue",
                order: CascadeOrder::new(Origin::Author, None, (0, 1, 0), 1, false),
            },
        ];

        let result = cascade(decls, false);
        assert_eq!(result.get("color"), Some(&"red".to_string()));
    }

    #[test]
    fn test_cascade_empty() {
        let result = cascade(vec![], false);
        assert!(result.is_empty());
    }

    /// R2921：`-webkit-line-clamp` 与 `line-clamp` 是同一属性的别名（值语法一致）。
    /// 未 canonical 化前二者各占独立槽位 → 同规则双声明都被应用、终值由 HashMap
    /// 迭代序（进程随机种子）决定 → line-clamp-019 结果进程级硬币翻转。
    /// canonical 化后同槽位按 CascadeOrder（position）竞争，**后声明者胜**。
    /// R3771 更新：prefixed 别名仅在 legacy `-webkit-box` 上下文参与竞争（css-overflow-3）；
    /// 胜出时置溯源键 `-webkit-line-clamp-origin`（单槽位 + origin 键 = 2 个 key）。
    #[test]
    fn test_cascade_webkit_line_clamp_canonicalized_to_line_clamp() {
        // 同规则同 specificity：`line-clamp: 2` 先声明、`-webkit-line-clamp: 4` 后声明，
        // 且带 `display: -webkit-box` + `-webkit-box-orient: vertical`（R3773 legacy 上下文
        // 双条件：缺 orient 声明按默认 horizontal → clamp 不适用，webkit-002）。
        let decls = vec![
            ("line-clamp", "2", false),
            ("-webkit-line-clamp", "4", false),
            ("display", "-webkit-box", false),
            ("-webkit-box-orient", "vertical", false),
        ];
        let order = CascadeOrder::new(Origin::Author, None, (0, 1, 0), 0, false);
        let cascaded = collect_declarations(&decls, Origin::Author, None, (0, 1, 0), 0);
        assert_eq!(cascaded.len(), 4);
        assert_eq!(cascaded[0].order, order);
        let result = cascade(cascaded, false);
        // 归一化为单槽位（后声明胜），溯源键随胜者并存。
        assert_eq!(result.get("line-clamp").map(String::as_str), Some("4"));
        assert_eq!(
            result.get("-webkit-line-clamp-origin").map(String::as_str),
            Some("true")
        );
        assert!(result.get("-webkit-line-clamp").is_none());
        // R4184：box 声明但无 `-webkit-box-orient: vertical`（默认 horizontal）→
        // has_legacy_webkit_box = false → prefixed（级联更晚）胜出且 legacy 语义不适用 =
        // 整条 no-op（webkit-002 的真实用例无标准声明，同样不 clamp——ref 5 行全显）。
        let decls = vec![
            ("line-clamp", "2", false),
            ("-webkit-line-clamp", "4", false),
            ("display", "-webkit-box", false),
        ];
        let cascaded = collect_declarations(&decls, Origin::Author, None, (0, 1, 0), 0);
        let result = cascade(cascaded, false);
        assert!(
            result.get("line-clamp").is_none(),
            "prefixed 更晚胜出（box 无 orient 非 legacy 上下文）→ 整条 no-op"
        );
        assert!(result.get("-webkit-line-clamp-origin").is_none());
        // R4184：无 legacy box 上下文 + 双写——prefixed 级联更晚（同 specificity 后声明）
        // → prefixed 胜出但 legacy 语义不适用 = **整条 no-op**（标准声明不回退，034 assert
        // 「whichever is greater in the cascade order wins … regardless」）。
        let decls = vec![("line-clamp", "2", false), ("-webkit-line-clamp", "4", false)];
        let cascaded = collect_declarations(&decls, Origin::Author, None, (0, 1, 0), 0);
        let result = cascade(cascaded, false);
        assert!(
            result.get("line-clamp").is_none(),
            "prefixed 更晚胜出且不适用 → 整条 no-op，标准不回退（034）"
        );
        assert!(result.get("-webkit-line-clamp-origin").is_none());
        // R4184：prefixed 级联更早（标准后声明）→ 标准胜出，照常应用。
        let decls = vec![("-webkit-line-clamp", "4", false), ("line-clamp", "2", false)];
        let cascaded = collect_declarations(&decls, Origin::Author, None, (0, 1, 0), 0);
        let result = cascade(cascaded, false);
        assert_eq!(
            result.get("line-clamp").map(String::as_str),
            Some("2"),
            "标准更晚胜出 → 照常应用"
        );
        assert!(result.get("-webkit-line-clamp-origin").is_none());
    }

    #[test]
    fn test_collect_declarations() {
        let decls = vec![("color", "red", false), ("display", "block", true)];

        let cascaded = collect_declarations(&decls, Origin::Author, None, (0, 1, 0), 0);
        assert_eq!(cascaded.len(), 2);
        assert_eq!(cascaded[0].property, "color");
        assert!(!cascaded[0].order.important);
        assert!(cascaded[1].order.important);
    }

    #[test]
    fn test_cascade_author_important_beats_ua_normal() {
        let ua_normal = CascadeOrder::new(Origin::UserAgent, None, (0, 0, 0), 0, false);
        let author_important = CascadeOrder::new(Origin::Author, None, (0, 0, 0), 0, true);
        // important 胜过 normal（无论来源）
        assert!(author_important > ua_normal);
    }

    #[test]
    fn test_cascade_ua_important_beats_author_important() {
        let author_important = CascadeOrder::new(Origin::Author, None, (0, 0, 0), 0, true);
        let ua_important = CascadeOrder::new(Origin::UserAgent, None, (0, 0, 0), 0, true);
        // important 时 UA > Author
        assert!(ua_important > author_important);
    }

    // ═══════════════════════════════════════════════════════════════════
    // 新增级联特异性测试
    // ═══════════════════════════════════════════════════════════════════

    #[test]
    /// ID 选择器特异性 (1,0,0) 胜过类选择器 (0,1,0)
    fn test_cascade_id_beats_class() {
        let class_sel = CascadeOrder::new(Origin::Author, None, (0, 1, 0), 0, false);
        let id_sel = CascadeOrder::new(Origin::Author, None, (1, 0, 0), 0, false);
        assert!(id_sel > class_sel);
    }

    #[test]
    /// 多个类选择器 (0,2,0) 胜过单个类选择器 (0,1,0)
    fn test_cascade_multiple_classes_beats_single() {
        let single = CascadeOrder::new(Origin::Author, None, (0, 1, 0), 0, false);
        let double = CascadeOrder::new(Origin::Author, None, (0, 2, 0), 0, false);
        assert!(double > single);
    }

    #[test]
    /// !important 胜过所有选择器特异性
    fn test_cascade_important_overrides_specificity() {
        let high_spec = CascadeOrder::new(Origin::Author, None, (1, 0, 0), 10, false);
        let low_spec_important = CascadeOrder::new(Origin::Author, None, (0, 0, 1), 0, true);
        assert!(low_spec_important > high_spec);
    }

    #[test]
    /// @layer 最后层胜过前面层（同优先级）
    fn test_cascade_layer_ordering() {
        let layer_0 = CascadeOrder::new(Origin::Author, Some(0), (0, 0, 1), 0, false);
        let layer_1 = CascadeOrder::new(Origin::Author, Some(1), (0, 0, 1), 0, false);
        let layer_2 = CascadeOrder::new(Origin::Author, Some(2), (0, 0, 1), 0, false);
        assert!(layer_2 > layer_1);
        assert!(layer_1 > layer_0);
        assert!(layer_2 > layer_0);
    }

    #[test]
    /// 属性选择器特异性 (0,1,0) 等于类选择器
    fn test_cascade_attribute_vs_class_specificity() {
        // 属性选择器 [type=text] 的特异性为 (0,1,0)，与 .text 相同
        // 同特异性时，后面的声明胜出
        let attr_sel = CascadeOrder::new(Origin::Author, None, (0, 1, 0), 0, false);
        let class_sel = CascadeOrder::new(Origin::Author, None, (0, 1, 0), 1, false);
        assert!(class_sel > attr_sel); // later position wins
    }

    #[test]
    /// cascade 函数测试：ID 选择器胜过类选择器
    fn test_cascade_function_id_vs_class() {
        let decls = vec![
            CascadedDeclaration {
                property: "color",
                value: "blue",
                order: CascadeOrder::new(Origin::Author, None, (0, 1, 0), 0, false),
            },
            CascadedDeclaration {
                property: "color",
                value: "red",
                order: CascadeOrder::new(Origin::Author, None, (1, 0, 0), 1, false),
            },
        ];
        let result = cascade(decls, false);
        assert_eq!(result.get("color"), Some(&"red".to_string())); // ID wins
    }

    #[test]
    /// 同优先级下位置靠后的声明胜出
    fn test_cascade_same_specificity_later_wins() {
        let decls = vec![
            CascadedDeclaration {
                property: "color",
                value: "red",
                order: CascadeOrder::new(Origin::Author, None, (0, 0, 1), 0, false),
            },
            CascadedDeclaration {
                property: "color",
                value: "green",
                order: CascadeOrder::new(Origin::Author, None, (0, 0, 1), 1, false),
            },
        ];
        let result = cascade(decls, false);
        assert_eq!(result.get("color"), Some(&"green".to_string()));
    }

    #[test]
    /// collect_declarations 带 layer_index
    fn test_collect_declarations_with_layer() {
        let decls = vec![("color", "red", false)];
        let cascaded = collect_declarations(&decls, Origin::Author, Some(2), (0, 1, 0), 10);
        assert_eq!(cascaded.len(), 1);
        assert_eq!(cascaded[0].order.layer_index, Some(2));
        assert_eq!(cascaded[0].order.position, 10);
    }

    // ═══════════════════════════════════════════════════════════════════
    // 新增级联边界条件测试
    // ═══════════════════════════════════════════════════════════════════

    #[test]
    /// 同优先级下后声明覆盖前声明
    fn test_same_specificity_later_decl_wins() {
        let decls = vec![
            CascadedDeclaration {
                property: "margin-top",
                value: "10px",
                order: CascadeOrder::new(Origin::Author, None, (0, 0, 1), 0, false),
            },
            CascadedDeclaration {
                property: "margin-top",
                value: "20px",
                order: CascadeOrder::new(Origin::Author, None, (0, 0, 1), 1, false),
            },
        ];
        let result = cascade(decls, false);
        assert_eq!(result.get("margin-top"), Some(&"20px".to_string()));
    }

    #[test]
    /// !important 覆盖正常声明（即使特异性更低）
    fn test_important_overrides_normal_declaration() {
        let decls = vec![
            CascadedDeclaration {
                property: "color",
                value: "blue",
                order: CascadeOrder::new(Origin::Author, None, (1, 0, 0), 0, false),
            },
            CascadedDeclaration {
                property: "color",
                value: "red",
                order: CascadeOrder::new(Origin::Author, None, (0, 0, 1), 1, true),
            },
        ];
        let result = cascade(decls, false);
        assert_eq!(result.get("color"), Some(&"red".to_string()));
    }

    #[test]
    /// specificity: ID > class > type
    fn test_specificity_id_gt_class_gt_type() {
        let type_sel = CascadeOrder::new(Origin::Author, None, (0, 0, 1), 0, false);
        let class_sel = CascadeOrder::new(Origin::Author, None, (0, 1, 0), 0, false);
        let id_sel = CascadeOrder::new(Origin::Author, None, (1, 0, 0), 0, false);
        assert!(id_sel > class_sel);
        assert!(class_sel > type_sel);
        assert!(id_sel > type_sel);
    }

    #[test]
    /// 同优先级同特异性时，位置靠后的声明胜出
    fn test_later_position_wins_at_same_specificity() {
        let early = CascadeOrder::new(Origin::Author, None, (0, 1, 0), 5, false);
        let late = CascadeOrder::new(Origin::Author, None, (0, 1, 0), 10, false);
        assert!(late > early);
    }

    #[test]
    /// 作者来源 important 仍然低于 UA 来源 important
    fn test_author_important_below_ua_important() {
        let ua_imp = CascadeOrder::new(Origin::UserAgent, None, (0, 0, 0), 0, true);
        let author_imp = CascadeOrder::new(Origin::Author, None, (1, 0, 0), 10, true);
        assert!(ua_imp > author_imp);
    }

    #[test]
    /// 用户来源 important 在作者来源 important 和 UA 来源 important 之间
    fn test_user_important_between_ua_and_author() {
        let ua_imp = CascadeOrder::new(Origin::UserAgent, None, (0, 0, 0), 0, true);
        let user_imp = CascadeOrder::new(Origin::User, None, (0, 0, 0), 0, true);
        let author_imp = CascadeOrder::new(Origin::Author, None, (0, 0, 0), 0, true);
        assert!(ua_imp > user_imp);
        assert!(user_imp > author_imp);
    }

    #[test]
    /// 未分层声明胜过分层声明
    fn test_unlayered_always_beats_layered() {
        let layered = CascadeOrder::new(Origin::Author, Some(5), (1, 0, 0), 10, false);
        let unlayered = CascadeOrder::new(Origin::Author, None, (0, 0, 1), 0, false);
        assert!(unlayered > layered);
    }

    #[test]
    /// 三个不同属性在级联中各自独立
    fn test_cascade_three_distinct_properties() {
        let decls = vec![
            CascadedDeclaration {
                property: "color",
                value: "red",
                order: CascadeOrder::new(Origin::Author, None, (0, 0, 1), 0, false),
            },
            CascadedDeclaration {
                property: "display",
                value: "flex",
                order: CascadeOrder::new(Origin::Author, None, (0, 0, 1), 1, false),
            },
            CascadedDeclaration {
                property: "opacity",
                value: "0.5",
                order: CascadeOrder::new(Origin::Author, None, (0, 0, 1), 2, false),
            },
        ];
        let result = cascade(decls, false);
        assert_eq!(result.len(), 3);
        assert_eq!(result.get("color"), Some(&"red".to_string()));
        assert_eq!(result.get("display"), Some(&"flex".to_string()));
        assert_eq!(result.get("opacity"), Some(&"0.5".to_string()));
    }

    #[test]
    /// cascade 对同一属性的多个声明只保留一个胜者
    fn test_cascade_single_winner_per_property() {
        let decls = vec![
            CascadedDeclaration {
                property: "color",
                value: "red",
                order: CascadeOrder::new(Origin::Author, None, (0, 0, 1), 0, false),
            },
            CascadedDeclaration {
                property: "color",
                value: "green",
                order: CascadeOrder::new(Origin::Author, None, (0, 1, 0), 1, false),
            },
            CascadedDeclaration {
                property: "color",
                value: "blue",
                order: CascadeOrder::new(Origin::Author, None, (1, 0, 0), 2, false),
            },
        ];
        let result = cascade(decls, false);
        assert_eq!(result.len(), 1);
        assert_eq!(result.get("color"), Some(&"blue".to_string()));
    }

    #[test]
    /// CascadeOrder 相等时比较结果
    fn test_cascade_order_equality() {
        let a = CascadeOrder::new(Origin::Author, None, (0, 1, 0), 5, false);
        let b = CascadeOrder::new(Origin::Author, None, (0, 1, 0), 5, false);
        assert_eq!(a, b);
        assert!(a >= b);
        assert!(a <= b);
    }

    #[test]
    /// collect_declarations 递增位置
    fn test_collect_declarations_position_increment() {
        let decls = vec![("a", "1", false), ("b", "2", true), ("c", "3", false)];
        let cascaded = collect_declarations(&decls, Origin::Author, None, (0, 0, 1), 100);
        assert_eq!(cascaded[0].order.position, 100);
        assert_eq!(cascaded[1].order.position, 101);
        assert_eq!(cascaded[2].order.position, 102);
    }

    #[test]
    /// 分层内 important 胜过未分层 normal
    fn test_layered_important_beats_unlayered_normal() {
        let layered_imp = CascadeOrder::new(Origin::Author, Some(0), (0, 0, 1), 0, true);
        let unlayered_normal = CascadeOrder::new(Origin::Author, None, (1, 0, 0), 10, false);
        assert!(layered_imp > unlayered_normal);
    }

    #[test]
    /// 用户来源 normal 胜过 UA 来源 normal
    fn test_user_normal_beats_ua_normal() {
        let ua = CascadeOrder::new(Origin::UserAgent, None, (1, 0, 0), 0, false);
        let user = CascadeOrder::new(Origin::User, None, (0, 0, 1), 0, false);
        assert!(user > ua);
    }

    // ── 新增边界测试 ──

    #[test]
    /// cascade 函数空声明返回空 map
    fn test_cascade_empty_declarations() {
        let result = cascade(vec![], false);
        assert!(result.is_empty(), "空声明应返回空 map");
    }

    #[test]
    /// cascade 函数单一声明返回正确值
    fn test_cascade_single_declaration() {
        let decls = vec![CascadedDeclaration {
            property: "color",
            value: "red",
            order: CascadeOrder::new(Origin::Author, None, (0, 0, 1), 0, false),
        }];
        let result = cascade(decls, false);
        assert_eq!(result.get("color"), Some(&"red".to_string()));
    }

    #[test]
    /// R2066：column-count 非法值（负数 / 非整数）须在级联时按未声明处理——
    /// 后到的非法声明不得胜出覆盖前到的合法值（CSS Multicol §3 + CSS error-handling）。
    fn test_cascade_column_count_invalid_filtered() {
        // column-count: 4; column-count: -1;  → 4 胜出（-1 非法被过滤）
        let decls = vec![
            CascadedDeclaration {
                property: "column-count",
                value: "4",
                order: CascadeOrder::new(Origin::Author, None, (0, 0, 1), 0, false),
            },
            CascadedDeclaration {
                property: "column-count",
                value: "-1",
                order: CascadeOrder::new(Origin::Author, None, (0, 0, 1), 1, false),
            },
        ];
        let result = cascade(decls, false);
        assert_eq!(
            result.get("column-count"),
            Some(&"4".to_string()),
            "非法 column-count:-1 应被过滤，保留合法 column-count:4"
        );

        // column-count: 4; column-count: 2.1;  → 4 胜出（2.1 非整数非法）
        let decls = vec![
            CascadedDeclaration {
                property: "column-count",
                value: "4",
                order: CascadeOrder::new(Origin::Author, None, (0, 0, 1), 0, false),
            },
            CascadedDeclaration {
                property: "column-count",
                value: "2.1",
                order: CascadeOrder::new(Origin::Author, None, (0, 0, 1), 1, false),
            },
        ];
        let result = cascade(decls, false);
        assert_eq!(
            result.get("column-count"),
            Some(&"4".to_string()),
            "非整数 column-count:2.1 应被过滤，保留合法 column-count:4"
        );

        // 全非法 → 属性不进级联结果（回退初值）
        let decls = vec![CascadedDeclaration {
            property: "column-count",
            value: "-5",
            order: CascadeOrder::new(Origin::Author, None, (0, 0, 1), 0, false),
        }];
        let result = cascade(decls, false);
        assert!(
            !result.contains_key("column-count"),
            "全非法 column-count 应不进级联结果（回退初值 Auto）"
        );
    }

    #[test]
    /// cascade 多属性各自保留最高优先级值（补充验证）
    fn test_cascade_multiple_properties_comprehensive() {
        let decls = vec![
            CascadedDeclaration {
                property: "color",
                value: "red",
                order: CascadeOrder::new(Origin::Author, None, (0, 0, 1), 0, false),
            },
            CascadedDeclaration {
                property: "color",
                value: "blue",
                order: CascadeOrder::new(Origin::Author, None, (0, 1, 0), 0, false),
            },
            CascadedDeclaration {
                property: "display",
                value: "block",
                order: CascadeOrder::new(Origin::Author, None, (0, 0, 1), 0, false),
            },
        ];
        let result = cascade(decls, false);
        assert_eq!(result.get("color"), Some(&"blue".to_string()), "高特异性胜出");
        assert_eq!(result.get("display"), Some(&"block".to_string()));
    }

    #[test]
    /// 同层级下后出现的声明胜出（位置递增）
    fn test_cascade_position_ordering() {
        let first = CascadeOrder::new(Origin::Author, None, (0, 0, 1), 0, false);
        let second = CascadeOrder::new(Origin::Author, None, (0, 0, 1), 1, false);
        assert!(second > first, "后出现的声明应胜出");
    }

    #[test]
    /// 高特异性胜过低特异性
    fn test_cascade_specificity_ordering() {
        let id_sel = CascadeOrder::new(Origin::Author, None, (1, 0, 0), 0, false);
        let class_sel = CascadeOrder::new(Origin::Author, None, (0, 1, 0), 0, false);
        let type_sel = CascadeOrder::new(Origin::Author, None, (0, 0, 1), 0, false);
        assert!(id_sel > class_sel, "ID 选择器应胜过类选择器");
        assert!(class_sel > type_sel, "类选择器应胜过类型选择器");
    }

    /// R3798：legacy `-webkit-box` **水平语义**映射（无 vertical orient + 有 box-pack/align
    /// flex 意图）——display 改写 flex/-inline-flex，`-webkit-box-pack` → `justify-content`、
    /// `-webkit-box-align` → `align-items`。driving: webkit-line-clamp-046（ref 即 flex +
    /// justify-content:center）。
    #[test]
    fn r3798_legacy_webkit_box_horizontal_maps_to_flex() {
        let order = CascadeOrder::new(Origin::Author, None, (0, 0, 1), 0, false);
        let decls = vec![
            CascadedDeclaration {
                property: "display",
                value: "-webkit-box",
                order: order.clone(),
            },
            CascadedDeclaration {
                property: "-webkit-line-clamp",
                value: "4",
                order: order.clone(),
            },
            CascadedDeclaration {
                property: "-webkit-box-align",
                value: "center",
                order: order.clone(),
            },
            CascadedDeclaration {
                property: "-webkit-box-pack",
                value: "center",
                order: order.clone(),
            },
        ];
        let result = cascade(decls, false);
        // display 改写 flex（水平语义）；pack/align 映射现代属性。
        assert_eq!(result.get("display"), Some(&"flex".to_string()));
        assert_eq!(result.get("justify-content"), Some(&"center".to_string()));
        assert_eq!(result.get("align-items"), Some(&"center".to_string()));
        // 无 orient:vertical → clamp 不适用（046 assert：仅 vertical 时 clamp 建立块盒）。
        assert_eq!(result.get("line-clamp"), None);
    }

    /// R3798 守卫（webkit-line-clamp-002）：box + clamp **无** pack/align（无 flex 意图）——
    /// 不映射 flex，display 声明照旧被丢（used 回退 block），ref 为普通块 5 行。
    #[test]
    fn r3798_legacy_webkit_box_without_pack_align_stays_dropped() {
        let order = CascadeOrder::new(Origin::Author, None, (0, 0, 1), 0, false);
        let decls = vec![
            CascadedDeclaration {
                property: "display",
                value: "-webkit-box",
                order: order.clone(),
            },
            CascadedDeclaration {
                property: "-webkit-line-clamp",
                value: "3",
                order: order.clone(),
            },
        ];
        let result = cascade(decls, false);
        assert_eq!(result.get("display"), None, "无 pack/align 时 -webkit-box 不改写 flex");
        assert_eq!(result.get("justify-content"), None);
        assert_eq!(result.get("align-items"), None);
    }

    /// R5401：legacy `-webkit-box` 水平语义 flex 映射的胜者溯源键 `-webkit-box-flex-origin`
    /// （R3771 `-webkit-line-clamp-origin` 同款机制）——仅当**映射值胜出**时置位；作者
    /// 显式 display:flex 胜出 → 元素是真 flex，不置（现代 align-* 照常适用）。
    #[test]
    fn r5401_webkit_box_flex_origin_key_winner_traced() {
        let order = CascadeOrder::new(Origin::Author, None, (0, 0, 1), 0, false);
        // ① 映射值是槽内唯一声明 → 胜出 → origin 键置位。
        let decls = vec![
            CascadedDeclaration {
                property: "display",
                value: "-webkit-box",
                order: order.clone(),
            },
            CascadedDeclaration {
                property: "-webkit-box-align",
                value: "end",
                order: order.clone(),
            },
        ];
        let result = cascade(decls, false);
        assert_eq!(result.get("display"), Some(&"flex".to_string()));
        assert_eq!(
            result.get("-webkit-box-flex-origin").map(String::as_str),
            Some("true"),
            "映射值胜出 → 溯源键置位"
        );
        // ② 同槽更高优先级作者显式 display:flex 胜出（R3798 既有语义）→ 不置键。
        let later = CascadeOrder::new(Origin::Author, None, (0, 0, 1), 1, false);
        let decls2 = vec![
            CascadedDeclaration {
                property: "display",
                value: "-webkit-box",
                order: order.clone(),
            },
            CascadedDeclaration {
                property: "-webkit-box-align",
                value: "end",
                order: order.clone(),
            },
            CascadedDeclaration {
                property: "display",
                value: "flex",
                order: later,
            },
        ];
        let result2 = cascade(decls2, false);
        assert_eq!(result2.get("display"), Some(&"flex".to_string()));
        assert!(
            result2.get("-webkit-box-flex-origin").is_none(),
            "作者显式 flex 胜出 → 元素是真 flex，不置溯源键"
        );
        // ③ 无 box-pack/align（无 flex 意图）→ display 不映射，无键。
        let decls3 = vec![CascadedDeclaration {
            property: "display",
            value: "-webkit-box",
            order,
        }];
        let result3 = cascade(decls3, false);
        assert_eq!(result3.get("display"), None);
        assert!(result3.get("-webkit-box-flex-origin").is_none());
    }

    /// k270：替换产物 `revert` origin 截止——author 胜者回退 UA 次优；author
    /// 非法声明（负 margin）不参与回退；无更低 origin 声明时耗尽返 None（交
    /// inheritance lone 关键字 ≈unset）。driving: revert-in-fallback
    /// （`margin: var(--unknown, revert)` 应回 UA 8px 而非初始 0px）。
    #[test]
    fn k270_revert_product_origin_cutoff() {
        let ua = CascadeOrder::new(Origin::UserAgent, None, (0, 0, 0), 0, false);
        let a0 = CascadeOrder::new(Origin::Author, None, (0, 0, 1), 0, false);
        let a1 = CascadeOrder::new(Origin::Author, None, (0, 0, 1), 1, false);
        let decls = vec![
            KwSubstDecl {
                value: "8px".to_string(),
                order: ua.clone(),
            },
            KwSubstDecl {
                value: "-1px".to_string(),
                order: a0.clone(),
            },
            KwSubstDecl {
                value: "var(--unknown, revert)".to_string(),
                order: a1.clone(),
            },
        ];
        let mut dummy = ComputedStyle::default();
        let (value, order) =
            kw_subst_cutoff_select("margin-top", &decls, &a1, "revert", false, &mut dummy).expect("UA 次优存在");
        assert_eq!(value, "8px");
        assert_eq!(order, ua.clone());
        // 无更低 origin → 耗尽 None。
        let only_author = vec![KwSubstDecl {
            value: "var(--u, revert)".to_string(),
            order: a1.clone(),
        }];
        assert!(kw_subst_cutoff_select("margin-top", &only_author, &a1, "revert", false, &mut dummy).is_none());
    }

    /// k270：替换产物 `revert-layer` cascade context 截止——高层胜者回退同
    /// origin 低层声明。driving: revert-layer-in-fallback（layer2
    /// `var(--unknown, revert-layer)` 应回 layer1 `--x:PASS`/`margin:1px`，
    /// 而非父表继承值）。
    #[test]
    fn k270_revert_layer_product_context_cutoff() {
        let l0 = CascadeOrder::new(Origin::Author, Some(0), (0, 1, 0), 0, false);
        let l1 = CascadeOrder::new(Origin::Author, Some(1), (0, 1, 0), 1, false);
        let decls = vec![
            KwSubstDecl {
                value: "1px".to_string(),
                order: l0.clone(),
            },
            KwSubstDecl {
                value: "var(--unknown, revert-layer)".to_string(),
                order: l1.clone(),
            },
        ];
        let mut dummy = ComputedStyle::default();
        let (value, order) = kw_subst_cutoff_select("margin-left", &decls, &l1, "revert-layer", false, &mut dummy)
            .expect("低层次优存在");
        assert_eq!(value, "1px");
        assert_eq!(order, l0);
        // 全部同层（无更低上下文）→ 耗尽 None。
        let same_layer = vec![
            KwSubstDecl {
                value: "2px".to_string(),
                order: l1.clone(),
            },
            KwSubstDecl {
                value: "var(--unknown, revert-layer)".to_string(),
                order: l1.clone(),
            },
        ];
        assert!(kw_subst_cutoff_select("margin-left", &same_layer, &l1, "revert-layer", false, &mut dummy).is_none());
    }

    /// k270：替换产物 `revert-rule` 排除消费声明自身取紧邻次优（cascade-7
    /// rule 粒度）。driving: revert-rule-in-fallback（`padding-left:
    /// var(--unknown, revert-rule)` 应回前一规则 `1px`）。
    #[test]
    fn k270_revert_rule_product_excludes_winner() {
        // k272：rule 粒度排除按 rule_seq——两条声明须异规则（构造字面量带
        // 段内序号；CascadeOrder::new 恒 0 会同规则互杀）。
        let r0 = CascadeOrder {
            origin: Origin::Author,
            layer_index: None,
            specificity: (0, 1, 0),
            position: 0,
            important: false,
            style_attribute: false,
            tree_context: 0,
            scope_root: None,
            rule_seq: 10,
        };
        let r1 = CascadeOrder {
            origin: Origin::Author,
            layer_index: None,
            specificity: (0, 1, 0),
            position: 1,
            important: false,
            style_attribute: false,
            tree_context: 0,
            scope_root: None,
            rule_seq: 11,
        };
        let decls = vec![
            KwSubstDecl {
                value: "1px".to_string(),
                order: r0.clone(),
            },
            KwSubstDecl {
                value: "var(--unknown, revert-rule)".to_string(),
                order: r1.clone(),
            },
        ];
        let mut dummy = ComputedStyle::default();
        let (value, order) = kw_subst_cutoff_select("padding-left", &decls, &r1, "revert-rule", false, &mut dummy)
            .expect("紧邻次优存在");
        assert_eq!(value, "1px");
        assert_eq!(order, r0);
    }

    /// k272：字面 `revert-rule` 链式回退——连续两条规则都写 revert-rule 时
    /// 逐规则续入排除集，落链底首条实体声明（cascade-5 §7.3.6「as if the
    /// current style rule had not been present at all」逐条重放）。driving:
    /// revert-rule-custom-property.html rule3→rule2→rule1 链。
    #[test]
    fn k272_revert_rule_chains_through_multiple_rules() {
        let mk = |pos: usize, seq: u32| CascadeOrder {
            origin: Origin::Author,
            layer_index: None,
            specificity: (0, 1, 0),
            position: pos,
            important: false,
            style_attribute: false,
            tree_context: 0,
            scope_root: None,
            rule_seq: seq,
        };
        // rule1(seq10)=green、rule2(seq11)=revert-rule、rule3(seq12)=
        // revert-rule（胜者）→ 链式排除 rule3/rule2，落 rule1 green。
        let r1 = mk(0, 10);
        let r2 = mk(1, 11);
        let r3 = mk(2, 12);
        let decls = vec![
            KwSubstDecl {
                value: "green".to_string(),
                order: r1.clone(),
            },
            KwSubstDecl {
                value: "revert-rule".to_string(),
                order: r2.clone(),
            },
            KwSubstDecl {
                value: "revert-rule".to_string(),
                order: r3.clone(),
            },
        ];
        let mut dummy = ComputedStyle::default();
        let (value, order) =
            kw_subst_cutoff_select("color", &decls, &r3, "revert-rule", false, &mut dummy).expect("链底存在");
        assert_eq!(value, "green");
        assert_eq!(order, r1);
    }

    /// k272：同块早前声明一并消失——胜者规则（同 rule_seq）内更早实体声明
    /// 不回退可见（cascade-5 §7.3.6 规则粒度：整条规则如同不存在）。
    #[test]
    fn k272_revert_rule_excludes_winner_rule_earlier_decls() {
        let mk = |pos: usize, seq: u32| CascadeOrder {
            origin: Origin::Author,
            layer_index: None,
            specificity: (0, 1, 0),
            position: pos,
            important: false,
            style_attribute: false,
            tree_context: 0,
            scope_root: None,
            rule_seq: seq,
        };
        // rule0(seq0)=red；rule1(seq1) 含 green(pos0)+revert-rule(pos1 胜者)
        // → 同块 green 一并排除，落 rule0 red。
        let r0 = mk(0, 0);
        let r1a = mk(1, 1);
        let r1b = mk(2, 1);
        let decls = vec![
            KwSubstDecl {
                value: "red".to_string(),
                order: r0.clone(),
            },
            KwSubstDecl {
                value: "green".to_string(),
                order: r1a,
            },
            KwSubstDecl {
                value: "revert-rule".to_string(),
                order: r1b.clone(),
            },
        ];
        let mut dummy = ComputedStyle::default();
        let (value, order) =
            kw_subst_cutoff_select("color", &decls, &r1b, "revert-rule", false, &mut dummy).expect("更低规则存在");
        assert_eq!(value, "red");
        assert_eq!(order, r0);
    }

    /// k272：custom property 回退旁表槽 0 链式——rule3/rule2 字面
    /// `revert-rule` 续入排除集，槽 0 落 rule1 green（gather RevertRule 臂
    /// 直取，driving: revert-rule-custom-property.html 全绿链）。
    #[test]
    fn k272_custom_kw_fallback_slot0_chains_revert_rule() {
        let mk = |pos: usize, seq: u32| CascadeOrder {
            origin: Origin::Author,
            layer_index: None,
            specificity: (0, 1, 0),
            position: pos,
            important: false,
            style_attribute: false,
            tree_context: 0,
            scope_root: None,
            rule_seq: seq,
        };
        let decls = vec![
            CascadedDeclaration {
                property: "--x",
                value: "green",
                order: mk(0, 10),
            },
            CascadedDeclaration {
                property: "--x",
                value: "revert-rule",
                order: mk(1, 11),
            },
            CascadedDeclaration {
                property: "--x",
                value: "revert-rule",
                order: mk(2, 12),
            },
        ];
        let fb = compute_custom_kw_fallbacks(&decls);
        assert_eq!(fb.get("--x").and_then(|f| f.0.clone()), Some("green".to_string()));
        // 同规则双声明：同块靠前声明不作回退目标（规则粒度）——单规则页槽 0 无处
        // 可去（None 不入表）。
        let same_rule = vec![
            CascadedDeclaration {
                property: "--y",
                value: "red",
                order: mk(0, 5),
            },
            CascadedDeclaration {
                property: "--y",
                value: "revert-rule",
                order: mk(1, 5),
            },
        ];
        let fb2 = compute_custom_kw_fallbacks(&same_rule);
        assert!(fb2.get("--y").and_then(|f| f.0.clone()).is_none());
    }

    /// k270：胜者含 var() 时旁表登记全量声明（含低优先级与 UA origin 形）。
    /// 字面关键字胜者不入表（slow path 已消解）。
    #[test]
    fn k270_kw_subst_decls_recorded_on_var_winner() {
        let ua = CascadeOrder::new(Origin::UserAgent, None, (0, 0, 0), 0, false);
        let a0 = CascadeOrder::new(Origin::Author, None, (0, 0, 1), 0, false);
        let a1 = CascadeOrder::new(Origin::Author, None, (0, 0, 1), 1, false);
        // ① 胜者含 var() → 登记 3 条声明。
        let decls = vec![
            CascadedDeclaration {
                property: "display",
                value: "block",
                order: ua.clone(),
            },
            CascadedDeclaration {
                property: "display",
                value: "grid",
                order: a0.clone(),
            },
            CascadedDeclaration {
                property: "display",
                value: "var(--unknown, revert)",
                order: a1.clone(),
            },
        ];
        let (result, _orders, _fallbacks, table, _ua, _rwo) = cascade_with_orders(decls, false);
        assert_eq!(
            result.get("display").map(String::as_str),
            Some("var(--unknown, revert)")
        );
        let recorded = table.get("display").expect("var() 胜者应登记旁表");
        assert_eq!(recorded.len(), 3);
        // ② 字面关键字胜者（revert slow path 消解回 UA）→ 不入表。
        let decls2 = vec![
            CascadedDeclaration {
                property: "display",
                value: "block",
                order: ua,
            },
            CascadedDeclaration {
                property: "display",
                value: "revert",
                order: a1,
            },
        ];
        let (_r2, _o2, _f2, table2, _ua2, _rwo2) = cascade_with_orders(decls2, false);
        assert!(table2.get("display").is_none(), "字面 revert 胜者不入旁表");
        let _ = a0;
    }

    /// k273：if() 窄放行臂——值含 if() 且出现 revert 族关键字 → 级联放行
    ///（4.76 站求值、4.77 站按消费声明重选）；无 revert 关键字的 if() 维持
    /// 拒（apply oracle 拒 raw 形同观测——attr-security-if 空洞 skip 稳持）。
    #[test]
    fn k273_if_decl_revert_keyword_cascade_admission() {
        let mut dummy = ComputedStyle::default();
        assert!(is_cascade_value_valid(
            "color",
            "if(style(--x:1000):red; else:revert-rule)",
            false,
            &mut dummy
        ));
        assert!(is_cascade_value_valid(
            "color",
            "if(style(--x:1000):revert-rule; else:red)",
            false,
            &mut dummy
        ));
        // 无 revert 关键字 → 窄门外维持拒（raw if() apply oracle 拒）。
        assert!(!is_cascade_value_valid(
            "color",
            "if(style(--x):red; else:blue)",
            false,
            &mut dummy
        ));
        // 词元假阳隔离：字符串字面内 revert 词无 if() 结构不触本臂（walks
        // 既有 apply oracle——color 文法拒字符串字面）。
        assert!(!is_cascade_value_valid("color", "\"revert-rule\"", false, &mut dummy));
    }

    /// k273：胜者值含 attr()/if() 调用时旁表登记（替换产物可为 revert 族
    /// 关键字——4.77 站消费；4.53 站 kw_name 门保证非关键字产物零动作）。
    #[test]
    fn k273_kw_subst_decls_recorded_on_if_attr_winners() {
        let ua = CascadeOrder::new(Origin::UserAgent, None, (0, 0, 0), 0, false);
        let a0 = CascadeOrder::new(Origin::Author, None, (0, 0, 1), 0, false);
        let a1 = CascadeOrder::new(Origin::Author, None, (0, 0, 1), 1, false);
        // ① 胜者含 if() → 登记。
        let decls = vec![
            CascadedDeclaration {
                property: "color",
                value: "green",
                order: ua.clone(),
            },
            CascadedDeclaration {
                property: "color",
                value: "red",
                order: a0.clone(),
            },
            CascadedDeclaration {
                property: "color",
                value: "if(style(--x:1000):red; else:revert-rule)",
                order: a1.clone(),
            },
        ];
        let (_r, _o, _f, table, _ua, _rwo) = cascade_with_orders(decls, false);
        assert!(table.get("color").is_some(), "if() 胜者应登记旁表");
        // ② 胜者含 attr() → 登记。
        let decls2 = vec![
            CascadedDeclaration {
                property: "color",
                value: "green",
                order: ua,
            },
            CascadedDeclaration {
                property: "color",
                value: "red",
                order: a0,
            },
            CascadedDeclaration {
                property: "color",
                value: "attr(data-unknown, revert-rule)",
                order: a1,
            },
        ];
        let (_r2, _o2, _f2, table2, _ua2, _rwo2) = cascade_with_orders(decls2, false);
        assert!(table2.get("color").is_some(), "attr() 胜者应登记旁表");
    }

    /// k273：4.77 站消费形——胜者 if() 声明（rule1）产物 revert-rule，
    /// 候选探测经 [`is_cascade_value_valid`] if() 窄放行臂不误丢，同规则
    /// red 排除（rule_seq 粒度），落 rule0 green（if-function-revert-rule
    /// 「works as a branch in if()」链）。
    #[test]
    fn k273_kw_subst_cutoff_select_admits_if_candidates() {
        let mk = |pos: usize, seq: u32| CascadeOrder {
            origin: Origin::Author,
            layer_index: None,
            specificity: (0, 1, 0),
            position: pos,
            important: false,
            style_attribute: false,
            tree_context: 0,
            scope_root: None,
            rule_seq: seq,
        };
        let r0 = mk(0, 0);
        let r1a = mk(1, 1);
        let r1b = mk(2, 1);
        let decls = vec![
            KwSubstDecl {
                value: "green".to_string(),
                order: r0.clone(),
            },
            KwSubstDecl {
                value: "red".to_string(),
                order: r1a,
            },
            KwSubstDecl {
                value: "if(style(--x:1000):red; else:revert-rule)".to_string(),
                order: r1b.clone(),
            },
        ];
        let mut dummy = ComputedStyle::default();
        let (value, order) =
            kw_subst_cutoff_select("color", &decls, &r1b, "revert-rule", false, &mut dummy).expect("更低规则存在");
        assert_eq!(value, "green");
        assert_eq!(order, r0);
    }

    // ===== k381：revert 族保留键槽位孪生弃置钉组 =====

    /// k381（探针 A1 形）：UA 逻辑 margin + font-style + @layer `all: revert-layer`
    /// 全展开——简写名（font）与物理别名（margin-top）保留键弃置，UA 胜者存活。
    #[test]
    fn k381_all_revert_layer_shorthand_physical_retained_dropped() {
        let decls = vec![
            CascadedDeclaration {
                property: "margin-block-start",
                value: "1em",
                order: CascadeOrder::new(Origin::UserAgent, None, (0, 0, 0), 0, false),
            },
            CascadedDeclaration {
                property: "margin-inline-start",
                value: "40px",
                order: CascadeOrder::new(Origin::UserAgent, None, (0, 0, 0), 1, false),
            },
            CascadedDeclaration {
                property: "font-style",
                value: "italic",
                order: CascadeOrder::new(Origin::UserAgent, None, (0, 0, 0), 2, false),
            },
            CascadedDeclaration {
                property: "all",
                value: "revert-layer",
                order: CascadeOrder::new(Origin::Author, Some(0), (0, 0, 0), 0, false),
            },
        ];
        let result = cascade(decls, false);
        assert_eq!(result.get("margin-block-start"), Some(&"1em".to_string()));
        assert_eq!(result.get("margin-inline-start"), Some(&"40px".to_string()));
        assert_eq!(result.get("font-style"), Some(&"italic".to_string()));
        assert!(!result.contains_key("margin-top"), "物理别名保留键应弃置");
        assert!(!result.contains_key("font"), "简写名保留键应弃置");
        // 非孪生长手保留键照常透传（R2386 通道不受影响）。
        assert_eq!(result.get("color"), Some(&"revert-layer".to_string()));
    }

    /// k381（探针 B3 形）：UA 逻辑 margin + @layer 直写物理
    /// `margin-top: revert-layer`——保留键弃置，UA 逻辑胜者喂槽。
    #[test]
    fn k381_direct_physical_revert_layer_dropped_ua_logical_survives() {
        let decls = vec![
            CascadedDeclaration {
                property: "margin-block-start",
                value: "1em",
                order: CascadeOrder::new(Origin::UserAgent, None, (0, 0, 0), 0, false),
            },
            CascadedDeclaration {
                property: "margin-inline-start",
                value: "40px",
                order: CascadeOrder::new(Origin::UserAgent, None, (0, 0, 0), 1, false),
            },
            CascadedDeclaration {
                property: "margin-top",
                value: "revert-layer",
                order: CascadeOrder::new(Origin::Author, Some(0), (0, 0, 0), 0, false),
            },
        ];
        let result = cascade(decls, false);
        assert!(!result.contains_key("margin-top"), "物理别名 revert-layer 保留键应弃置");
        assert_eq!(result.get("margin-block-start"), Some(&"1em".to_string()));
        assert_eq!(result.get("margin-inline-start"), Some(&"40px".to_string()));
    }

    /// k381（探针 A7/C1 形）：UA font-style + 简写名 `font: revert`——保留键弃置，
    /// UA 长手胜者存活。
    #[test]
    fn k381_shorthand_revert_dropped_ua_longhand_survives() {
        let decls = vec![
            CascadedDeclaration {
                property: "font-style",
                value: "italic",
                order: CascadeOrder::new(Origin::UserAgent, None, (0, 0, 0), 0, false),
            },
            CascadedDeclaration {
                property: "font",
                value: "revert",
                order: CascadeOrder::new(Origin::Author, Some(0), (0, 0, 0), 0, false),
            },
        ];
        let result = cascade(decls, false);
        assert!(!result.contains_key("font"), "简写名 revert 保留键应弃置");
        assert_eq!(result.get("font-style"), Some(&"italic".to_string()));
    }

    /// k381：物理别名**裸 `revert`** 保留键照常保留（k319 find_revert_fallback
    /// 槽映射臂消费；revert-val-005 通道）。
    #[test]
    fn k381_retained_revert_physical_alias_kept_for_slot_fallback() {
        let decls = vec![
            CascadedDeclaration {
                property: "font-style",
                value: "italic",
                order: CascadeOrder::new(Origin::UserAgent, None, (0, 0, 0), 0, false),
            },
            CascadedDeclaration {
                property: "margin-top",
                value: "revert",
                order: CascadeOrder::new(Origin::Author, None, (0, 0, 0), 0, false),
            },
        ];
        let result = cascade(decls, false);
        assert_eq!(result.get("margin-top"), Some(&"revert".to_string()));
    }

    /// k381：弃置门只限 revert 族——`margin: inherit` 保留键照常透传（自洽解析）。
    #[test]
    fn k381_retained_non_revert_shorthand_kept() {
        let decls = vec![CascadedDeclaration {
            property: "margin",
            value: "inherit",
            order: CascadeOrder::new(Origin::Author, None, (0, 0, 0), 0, false),
        }];
        let result = cascade(decls, false);
        assert_eq!(result.get("margin"), Some(&"inherit".to_string()));
    }

    /// k381：孤立长手 revert-layer 保留键照常透传（R2386 通道不变）。
    #[test]
    fn k381_lone_longhand_revert_layer_passthrough() {
        let decls = vec![CascadedDeclaration {
            property: "color",
            value: "revert-layer",
            order: CascadeOrder::new(Origin::Author, None, (0, 0, 0), 0, false),
        }];
        let result = cascade(decls, false);
        assert_eq!(result.get("color"), Some(&"revert-layer".to_string()));
    }

    /// k381（探针 A6 全形 apply 复制）：UA display+font-style + @layer
    /// `all: revert-layer` → inheritance 主循环后 font_style 槽恒 Italic
    /// （弃置前该槽随胜者 map 迭代序在 Italic/Normal 翻面＝per-render 硬币）。
    #[test]
    fn k381_apply_deterministic_font_style_under_all_revert_layer() {
        let decls = vec![
            CascadedDeclaration {
                property: "display",
                value: "block",
                order: CascadeOrder::new(Origin::UserAgent, None, (0, 0, 0), 0, false),
            },
            CascadedDeclaration {
                property: "font-style",
                value: "italic",
                order: CascadeOrder::new(Origin::UserAgent, None, (0, 0, 0), 1, false),
            },
            CascadedDeclaration {
                property: "all",
                value: "revert-layer",
                order: CascadeOrder::new(Origin::Author, Some(0), (0, 0, 0), 0, false),
            },
        ];
        let cascaded = cascade(decls, false);
        let parent = crate::ComputedStyle::default();
        let style = crate::inheritance::compute_inherited_style(Some(&parent), &cascaded);
        assert_eq!(
            style.font_style,
            zero_css_parser::values::FontStyleValue::Italic,
            "UA italic 胜者必须存活（弃置前随迭代序翻面）"
        );
    }
}
