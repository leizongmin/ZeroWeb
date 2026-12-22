//! CSS AST 数据结构。
//!
//! 定义 CSS 样式表的抽象语法树结构。

use crate::values::{FontFeatureSettingsValue, FontVariationSettingsValue, types::FontStyleValue};

/// CSS 样式表 AST。
#[derive(Debug, Clone)]
pub struct Stylesheet {
    /// 样式表中的规则列表。
    pub rules: Vec<Rule>,
}

/// CSS 规则。
#[derive(Debug, Clone)]
pub enum Rule {
    /// 样式规则（选择器 + 声明块）。
    Style(StyleRule),
    /// @规则。
    At(AtRule),
    /// @keyframes 规则。
    Keyframes(KeyframesRule),
    /// @layer 规则。
    Layer(LayerRule),
    /// @import 规则。
    Import(ImportRule),
    /// @supports 规则。
    Supports(SupportsRule),
    /// @container 规则。
    Container(ContainerRule),
    /// @font-face 规则。
    FontFace(FontFaceRule),
    /// @font-feature-values 规则。
    FontFeatureValues(FontFeatureValuesRule),
    /// @font-palette-values 规则（css-fonts-4 §font-palette-values）。
    FontPaletteValues(FontPaletteValuesRule),
    /// @page 规则（CSS Paged Media）。
    Page(PageRule),
    /// @property 规则（CSS Properties and Values API）。
    Property(PropertyRule),
    /// @counter-style 规则（CSS Counter Styles 3 §3）。driving: R2392。
    CounterStyle(CounterStyleRule),
    /// @position-try 规则（CSS Anchor Positioning §position-try-fallbacks）。
    /// 块体为描述符声明列表（inset/margin/size/self-alignment/position-anchor/
    /// position-area 族；白名单校验归 CSSOM 面与 cascade 应用面）。driving:
    /// wptfyi-css at-position-try-cssom（CSSPositionTryRule CSSOM 读面 wire 通道）。
    PositionTry(PositionTryRule),
    /// @function 规则（css-mixins-1 §2.1）。driving: wptfyi-css k109
    /// custom-function 8 键（random-in-custom-function.tentative.html）。
    Function(FunctionRule),
}

/// CSS @import 规则。
///
/// 格式：`@import url("path") media-query;` 或 `@import "path" media-query;`
#[derive(Debug, Clone)]
pub struct ImportRule {
    /// 导入的 URL。
    pub url: String,
    /// 媒体查询列表（可选）。
    pub media_queries: Vec<String>,
}

/// CSS 样式规则。
#[derive(Debug, Clone)]
pub struct StyleRule {
    /// 选择器列表。
    pub selectors: Vec<Selector>,
    /// 声明列表。
    pub declarations: Vec<Declaration>,
    /// k117：`@apply` 展开产物规则标记（css-mixins-1 §cssom）——`@apply` 块
    /// 编译出条目形（原文回读载体）与展开形（求值域声明）两条并存；展开形
    /// 仅参与级联求值，CSSOM 枚举面（wire/shim）按此跳过（spec 形：cssRules
    /// 单条 cssText 含 @apply 条目——mixin-cssom `ss.cssRules.length==1` 形）。
    pub apply_expanded: bool,
}

/// CSS @规则。
#[derive(Debug, Clone)]
pub struct AtRule {
    /// @规则名称（如 `media`、`supports`、`layer`、`import`）。
    pub name: String,
    /// 前导部分（如 `@media screen and (max-width: 600px)` 的条件部分）。
    pub prelude: String,
    /// 规则体。
    pub body: AtRuleBody,
}

/// @规则体。
#[derive(Debug, Clone)]
pub enum AtRuleBody {
    /// 包含规则列表的块（如 `@media` 的花括号内容）。
    Block(Vec<Rule>),
    /// 以分号结束的语句（如 `@import`）。
    Statement,
}

/// CSS @font-face 规则。
///
/// 格式：`@font-face { font-family: "X"; src: url("X.woff") format("woff"); }`
/// 提取字体族名、src URL 及 face matching/feature 描述符。
#[derive(Debug, Clone)]
pub struct FontFaceRule {
    /// 字体族名（`font-family` 描述符的值，已去引号）。
    pub family: String,
    /// `src` 描述符中解析出的 URL 列表（按出现顺序，已去 url() 包裹与引号）。
    pub sources: Vec<String>,
    /// `font-weight` 描述符解析为绝对权重（100-900）：`normal`→400、`bold`→700、
    /// 数字原值；`lighter`/`bolder`（相对，需父上下文）或缺失 → `None`（视为 normal/400）。
    /// 供生产注册按 weight 构 `{family}:700` 粗体键（R2417 font-weight matching）。
    pub weight: Option<u16>,
    /// `font-style` 描述符（R2493 font-style matching）：`normal`/`italic`/`oblique`
    /// 原值；缺失 → `None`（视为 normal/upright）。供生产注册按 style 构
    /// `{family}:italic`（italic/oblique）键，painter `resolve_font_id` 选用。
    pub style: Option<FontStyleValue>,
    /// `font-stretch` 描述符解析后的百分比（`normal` = 100）；缺失或非法为 `None`。
    pub stretch: Option<f32>,
    /// `size-adjust` 描述符解析后的缩放因子（`150%` = 1.5）；缺失或非法为 `None`。
    pub size_adjust: Option<f32>,
    /// `font-feature-settings` descriptor；缺失或 `normal` 表示无 face 级覆盖。
    pub feature_settings: FontFeatureSettingsValue,
    /// `font-variation-settings` descriptor；缺失或 `normal` 表示无 face 级 axis 默认值。
    pub variation_settings: FontVariationSettingsValue,
    /// `unicode-range` descriptor 的闭区间列表；空列表表示 unrestricted。
    pub unicode_ranges: Vec<(u32, u32)>,
}

/// `@font-feature-values` 中的 alias 类型。
/// https://drafts.csswg.org/css-fonts-4/#font-feature-values
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FontFeatureValueKind {
    /// `@stylistic` → OpenType `salt`。
    Stylistic,
    /// `@styleset` → OpenType `ssNN`。
    Styleset,
    /// `@character-variant` → OpenType `cvNN`。
    CharacterVariant,
    /// `@swash` → OpenType `swsh` / `cswh`。
    Swash,
    /// `@ornaments` → OpenType `ornm`。
    Ornaments,
    /// `@annotation` → OpenType `nalt`。
    Annotation,
}

/// 单个 `@font-feature-values` alias 定义。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FontFeatureValueDefinition {
    /// alias 所属类型。
    pub kind: FontFeatureValueKind,
    /// CSS 自定义标识符。
    pub name: String,
    /// 非负整数值；不同类型允许 1 个或多个。
    pub values: Vec<u32>,
}

/// CSS `@font-feature-values` 规则。
#[derive(Debug, Clone)]
pub struct FontFeatureValuesRule {
    /// 适用的 font-family 名称（已去引号）。
    pub families: Vec<String>,
    /// 六类内部 at-rule 中解析出的 alias 定义。
    pub definitions: Vec<FontFeatureValueDefinition>,
}

/// CSS @page 规则（Paged Media）。
///
/// 格式：`@page { size: A4; margin: 2cm; }`（prelude 可为命名页 `:first` 等，当前忽略）。
/// 解析 `size` 描述符为像素 `(width, height)` 与 `margin` 描述符为 `(top, right, bottom, left)`
/// 像素（1-4 值简写，同 CSS margin）；命名页 / 页边距盒为后续切片。`size`/`margin` 用于
/// Print 媒体分页的页几何（覆盖默认 A4 + 0 边距）。
#[derive(Debug, Clone)]
pub struct PageRule {
    /// 解析后的页尺寸（px），`None` = `size` 缺失或无效（调用方回退默认 A4）。
    pub size: Option<(f32, f32)>,
    /// 解析后的页边距 `(top, right, bottom, left)` px，`None` = `margin` 缺失或无效（回退 0）。
    /// R2011 P4-followup：垂直边距驱动分页内容区（水平边距待 layout-width-for-print 切片）。
    pub margin: Option<(f32, f32, f32, f32)>,
}

/// CSS `@property` 规则（CSS Properties and Values API Level 1）。
///
/// 格式：`@property --foo { syntax: "<color>"; inherits: false; initial-value: #c0ffee; }`
/// 注册自定义属性 `--foo`，给定语法、是否继承、初始值。注册后，未显式声明的 `var(--foo)`
/// 解析为 `initial-value`（而非 invalid）；`inherits` 控制该值是否像普通自定义属性一样继承。
///
/// 当前仅消费描述符的原始值（`syntax` 不做值校验/类型强制——按 CSS 规范 `syntax` 为 `*`
/// 时 `initial-value` 可缺省，其余情形须有初值；此处宽容存储，由 style-system 在
/// `var()` 解析时用作兜底默认值）。
#[derive(Debug, Clone)]
pub struct PropertyRule {
    /// 自定义属性名（含 `--` 前缀，如 `--foo`）。
    pub name: String,
    /// `syntax` 描述符原始值（如 `<color>`、`<length>`、`*`）。
    pub syntax: String,
    /// `inherits` 描述符（`true`/`false`）。
    pub inherits: bool,
    /// `initial-value` 描述符原始值；`None` = 缺省（仅 `syntax: "*"` 时合法）。
    pub initial_value: Option<String>,
}

/// CSS `@function` 规则（css-mixins-1 §2.1）。
///
/// 格式：`@function --foo(--a <length>, --b: 10px) returns <length> { --x: …; result: …; }`
/// 定义自定义函数，属性值中以 `<dashed-function>`（`--foo(…)`）调用，计算值期
/// 替换为 `result` 描述符求值产物。driving: wptfyi-css k109 custom-function 8 键
/// （random-in-custom-function.tentative.html）。
/// <https://drafts.csswg.org/css-mixins-1/#function-rule>
#[derive(Debug, Clone, PartialEq)]
pub struct FunctionRule {
    /// 函数名（含 `--` 前缀，如 `--foo`；§2.1.1 `<function-token>` 双杠门）。
    pub name: String,
    /// 参数列表（§2.1.1 `<function-parameter>`；缺省空集；重名 → 规则 invalid）。
    pub params: Vec<FunctionParam>,
    /// 返回类型原文（`returns` 后 `<css-type>`，如 `<number>`；`None` = 缺省
    /// `type(*)`——result 不注册）。
    pub returns: Option<String>,
    /// body 条目（locals custom properties ＋ `result` 描述符＋条件规则组，
    /// 源序保留；§4 执行模型：重复声明后者胜；k124 §conditional-rules——
    /// 条件满足的组按源序原地展开）。
    pub body: Vec<FunctionBodyItem>,
    /// k128 级联层 rank（css-cascade-5 全局层序表位次——`@layer` 声明/块
    /// 首现序跨表累积；`UNLAYERED` = 无层包装，强于所有层）。同名裁决：
    /// §2.1.1「the rule in the stronger cascade layer wins, and rules defined
    /// later win within the same layer」——collect 端 rank 大者胜、同 rank
    /// 后扫胜。k117 `MixinDef.layer` 同型同源（`enter_layer_collect`）。
    pub layer: u32,
}

/// `@function` body 条目（css-mixins-1 §conditional-rules，k124）：平面声明
/// 或条件规则组。求值端条件满足时组内条目按源序原地展开（last-wins 语义与
/// 平面声明一致）。
#[derive(Debug, Clone, PartialEq)]
pub enum FunctionBodyItem {
    /// 声明（local custom property 或 `result` 描述符）。
    Decl(FunctionDecl),
    /// 条件规则组（`@supports`/`@media`/`@container` 外壳）。
    Conditional(FunctionConditionalGroup),
}

/// 条件规则组（css-mixins-1 §conditional-rules）。
#[derive(Debug, Clone, PartialEq)]
pub struct FunctionConditionalGroup {
    /// 条件判别（三臂之一）。
    pub kind: FunctionCondKind,
    /// 组内条目（递归——嵌套条件组按源序）。
    pub children: Vec<FunctionBodyItem>,
}

/// 条件臂（css-mixins-1 §conditional-rules：组判定复用各条件语法求值）。
#[derive(Debug, Clone, PartialEq)]
pub enum FunctionCondKind {
    /// `@supports (…)`——css-conditional-4。
    Supports(SupportsCondition),
    /// `@media (…)`——css-conditional-3（逗号列表＝OR）。
    Media(Vec<crate::media_query::MediaQuery>),
    /// `@container (…)`——css-contain-3（无名条件＝最近容器）。
    Container(ContainerCondition),
}

/// `@function` 参数（css-mixins-1 §2.1.1 `<function-parameter>`）。
#[derive(Debug, Clone, PartialEq)]
pub struct FunctionParam {
    /// 参数名（含 `--` 前缀）。
    pub name: String,
    /// 参数类型原文（如 `<number>`、`type(<number> | <percentage>)`）；
    /// `None` = 无类型（不注册）。
    pub ty: Option<String>,
    /// 默认值原文；`None` = 无 default（guaranteed-invalid）。
    pub default: Option<String>,
}

/// `@function` body 声明（css-mixins-1 §2.1.2）。
#[derive(Debug, Clone, PartialEq)]
pub struct FunctionDecl {
    /// 声明名：`result` 描述符，或 local custom property 名（`--x`）。
    pub name: String,
    /// 声明值原文。
    pub value: String,
}

/// `@counter-style` 计数系统算法（CSS Counter Styles 3 §3.1.4）。
/// driving: R2392（slice 1 实现 cyclic/fixed/symbolic/alphabetic/numeric）。
#[derive(Debug, Clone, PartialEq)]
pub enum CounterSystem {
    /// `cyclic`：循环遍历 symbols（i-1 % len）。
    Cyclic,
    /// `fixed [N]`：固定序列，N 为首符号值（默认 1）；超出范围走 fallback。
    Fixed(Option<i32>),
    /// `symbolic`：重复 symbol（i 个 × 对应 symbol）。
    Symbolic,
    /// `alphabetic`：位置制（无零位），如 a-z/aa-zz。
    Alphabetic,
    /// `numeric`：位置制（含零位），如 0-9/00-99。
    Numeric,
    /// `additive`：加法表（Roman 式）；slice 1 仅 parse 保留，应用 defer。
    Additive,
    /// `extends <name>`：继承内置/已定义样式；slice 1 仅 parse 保留，应用 defer。
    Extends(String),
}

/// @counter-style 规则（CSS Counter Styles 3 §3）。
///
/// 格式：`@counter-style <name> { system: cyclic; symbols: "a" "b"; suffix: ") "; }`
/// 解析 `system`/`symbols`/`additive-symbols`/`prefix`/`suffix`/`fallback`/`range`/`negative`/`pad`
/// 描述符为类型化字段；`speak-as` 描述符 slice 2 仍忽略（应用 defer）。
/// 非法规则（无名 / 无 system / symbols 不足 / additive 无 additive-symbols）返回 None 由上层丢弃。
#[derive(Debug, Clone)]
pub struct CounterStyleRule {
    /// 计数器样式名（`list-style-type` 引用键）。
    pub name: String,
    /// `system` 描述符（缺省 `symbolic`）。
    pub system: CounterSystem,
    /// `symbols` 描述符（已逐个去引号/空白切分）。
    pub symbols: Vec<String>,
    /// `additive-symbols` 描述符（`<integer> && <symbol>` 对，已按 weight 降序排序）。
    /// driving: R2394 slice 2（additive 系统算法所需）。
    pub additive_symbols: Vec<(i32, String)>,
    /// `prefix` 描述符（缺省 `""`）。
    pub prefix: String,
    /// `suffix` 描述符（缺省 `". "`，period + space；`""` 显式置空）。
    pub suffix: String,
    /// `fallback` 描述符（缺省 `"decimal"`）。
    pub fallback: String,
    /// `range` 描述符（`[lower upper]` 对列表，`infinite`→i32::{MIN,MAX}）。
    /// `None` = 缺省（按系统默认 range；slice 2 仅应用此显式 range）。
    /// driving: R2394 slice 2（extends + range 越界 fallback 所需）。
    pub range: Option<Vec<(i32, i32)>>,
    /// `negative` 描述符（缺省 `("-", "")`）。
    /// https://drafts.csswg.org/css-counter-styles-3/#counter-style-negative
    pub negative: (String, String),
    /// `pad` 描述符（`<integer [0,∞]> && <symbol>`）；`None` = 无 padding。
    /// https://drafts.csswg.org/css-counter-styles-3/#counter-style-pad
    pub pad: Option<(i32, String)>,
}

/// `@font-palette-values` 规则（css-fonts-4 §font-palette-values）。
///
/// 格式：`@font-palette-values --foo { font-family: my-font; base-palette: 3;
/// override-colors: 1 green; }`。描述符按首写胜存储（css-fonts-4 描述符
/// cascade：invalid 声明弃行、合法前写保留——wptfyi-css 刀 FONT-2：
/// random-in-descriptors basePalette/overrideColors 读回门＋
/// sibling-function-descriptors 同族 2 键）。
#[derive(Debug, Clone)]
pub struct FontPaletteValuesRule {
    /// 规则名（prelude custom ident，如 `--foo`）。
    pub name: String,
    /// `font-family` 描述符原始值；`None` = 缺省。
    pub font_family: Option<String>,
    /// `base-palette` 描述符原始值；`None` = 缺省。
    pub base_palette: Option<String>,
    /// `override-colors` 描述符原始值；`None` = 缺省。
    pub override_colors: Option<String>,
}

/// @keyframes 规则。
#[derive(Debug, Clone)]
pub struct KeyframesRule {
    /// 动画名称。
    pub name: String,
    /// 名称 token 形（css-animations-1 §typedef-keyframes-name：<custom-ident> |
    /// <string>；CSSOM 串化保形——string 形名带引号重排（`"none"` 重解析归
    /// String token 绕 custom-ident CSS-wide 排除），ident 形裸排。刀 KF）。
    pub name_is_string: bool,
    /// 关键帧列表。
    pub keyframes: Vec<KeyframeBlock>,
}

/// @layer 规则。
///
/// CSS 级联层，用于控制样式的级联顺序。
/// 格式：`@layer <name> { <rules> }` 或 `@layer <name>;`（声明-only）。
#[derive(Debug, Clone)]
pub struct LayerRule {
    /// 层名称（可能为空字符串表示匿名层）。
    pub name: String,
    /// 层内的规则列表。
    pub rules: Vec<Rule>,
}

/// 单个关键帧块（如 `0% { ... }` 或 `from { ... }`）。
#[derive(Debug, Clone)]
pub struct KeyframeBlock {
    /// 关键帧选择器列表（如 `0%`、`50%`、`100%`、`from`、`to`）。
    pub selectors: Vec<KeyframeSelector>,
    /// 声明列表。
    pub declarations: Vec<Declaration>,
}

/// 关键帧选择器。
#[derive(Debug, Clone, PartialEq)]
pub enum KeyframeSelector {
    /// 百分比（0.0 - 100.0）。
    Percentage(f64),
    /// from（等同 0%）。
    From,
    /// to（等同 100%）。
    To,
}

/// CSS 声明（属性名 + 值）。
#[derive(Debug, Clone)]
pub struct Declaration {
    /// 属性名。
    pub property: String,
    /// 属性值（原始字符串）。
    pub value: String,
    /// 是否为 `!important` 声明。
    pub important: bool,
}

// ── 选择器 ────────────────────────────────────────────────────────────

/// CSS 选择器。
#[derive(Debug, Clone)]
pub struct Selector {
    /// 选择器列表中的单个复杂选择器。
    pub complex: ComplexSelector,
}

/// 复杂选择器（含组合器的选择器链）。
#[derive(Debug, Clone)]
pub struct ComplexSelector {
    /// 复合选择器链：从右到左排列（最右边是最终匹配的目标）。
    /// 每个元素是 (复合选择器, 组合器)，组合器表示与左边元素的关系。
    pub parts: Vec<(CompoundSelector, Option<Combinator>)>,
}

/// 组合器。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Combinator {
    /// 后代（空格）。
    Descendant,
    /// 子元素（`>`）。
    Child,
    /// 相邻兄弟（`+`）。
    NextSibling,
    /// 通用兄弟（`~`）。
    SubsequentSibling,
}

/// 复合选择器（无组合器的选择器组合）。
#[derive(Debug, Clone)]
pub struct CompoundSelector {
    /// 类型选择器（标签名或 `*`）。
    pub type_selector: Option<TypeSelector>,
    /// 子类选择器列表。
    pub subclass_selectors: Vec<SubclassSelector>,
}

/// 类型选择器。
#[derive(Debug, Clone)]
pub enum TypeSelector {
    /// 标签名（如 `div`、`span`）。
    Tag(String),
    /// 通配符（`*`）。
    Universal,
    /// 命名空间限定类型选择器（R3757，CSS Namespaces 3 §3.1：`prefix|name` / `*|name`）。
    /// `ns` = 已注册前缀解析出的命名空间 URL（`*|` 时 `None` = 任意命名空间）。
    /// 未注册前缀使整条选择器非法（解析期拒绝），不会构造此变体。
    Namespaced {
        /// 命名空间 URL（`*|` = None 表示任意命名空间）。
        ns: Option<String>,
        /// 本地名（空 = `|*` 通配本地名）。
        name: String,
    },
}

/// 子类选择器。
#[derive(Debug, Clone)]
pub enum SubclassSelector {
    /// ID 选择器（`#id`）。
    Id(String),
    /// 类选择器（`.class`）。
    Class(String),
    /// 属性选择器。
    Attribute(AttributeSelector),
    /// 伪类选择器。
    PseudoClass(PseudoClassSelector),
    /// 伪元素选择器。
    PseudoElement(PseudoElementSelector),
    /// CSS 嵌套选择器 `&`（CSS Nesting Module Level 1）。
    ///
    /// 作为子类选择器标记存放（而非 `TypeSelector` 变体），因为 `&` 可与类型选择器
    /// 共存于同一复合选择器（如 `div&`、`&.cls`），而 `type_selector` 是单值 `Option`。
    /// `&` 仅出现在**未编译**的嵌套选择器中；解析阶段会被 compile 算法替换为父级
    /// 选择器化合物（见 `parser::compile_style_rule`），编译后的规则不含 `Nesting`。
    /// specificity 贡献 0（与父级合并后特异性自然正确），matcher 兜底按「匹配任意」处理。
    Nesting,
}

/// 属性选择器值的大小写修饰符（CSS Selectors Level 4 §6.3）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AttrCaseModifier {
    /// 缺省修饰符：按文档语言默认决定大小写敏感性（HTML 不敏感、XML/XHTML 敏感）。
    #[default]
    Default,
    /// `[attr=val s]`：强制大小写敏感，覆盖文档语言默认。
    Sensitive,
    /// `[attr=val i]`：强制 ASCII 大小写不敏感，覆盖文档语言默认。
    Insensitive,
}

/// 属性选择器命名空间前缀形态（CSS Namespaces §css-attr-selectors；类型选择器
/// R3757 [`TypeSelector::Namespaced`] 同构——前缀在解析期经样式表 `@namespace`
/// 声明表解析为 URL，未注册前缀使整条选择器非法）。
/// <https://www.w3.org/TR/css-namespaces/#css-attr-selectors>
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AttrNamespace {
    /// `[attr]` 无前缀——既有限定名查找语义不变（Selectors 4 any-ns 缺省语义
    /// FIXME 挂账，改动面收敛显式前缀形，k38393）。
    Bare,
    /// `*|attr` 显式任意命名空间（按 **local name** 对任意 ns 属性命中）。
    AnyNs,
    /// `|attr` 显式无命名空间（null namespace——仅命中无 ns 声明的属性）。
    NoNs,
    /// `prefix|attr` 已注册前缀——`@namespace` 解析出的命名空间 URL。
    Url(String),
}

/// 属性选择器。
#[derive(Debug, Clone)]
pub struct AttributeSelector {
    /// 属性名（ns 前缀剥离后的 local name）。
    pub name: String,
    /// 命名空间前缀形态。
    pub namespace: AttrNamespace,
    /// 匹配操作。
    pub matcher: AttributeMatcher,
    /// Selectors Level 4 大小写修饰符（缺省 / `i` / `s`）。
    pub case: AttrCaseModifier,
}

/// 属性匹配操作。
#[derive(Debug, Clone)]
pub enum AttributeMatcher {
    /// 属性存在（`[attr]`）。
    Exists,
    /// 精确匹配（`[attr=val]`）。
    Exact(String),
    /// 空格分隔列表包含（`[attr~=val]`）。
    Includes(String),
    /// 破折号匹配（`[attr|=val]`）。
    DashMatch(String),
    /// 前缀匹配（`[attr^=val]`）。
    Prefix(String),
    /// 后缀匹配（`[attr$=val]`）。
    Suffix(String),
    /// 子串匹配（`[attr*=val]`）。
    Substring(String),
}

/// 伪类选择器。
#[derive(Debug, Clone)]
pub enum PseudoClassSelector {
    /// 简单伪类（无参数，如 `:hover`、`:focus`）。
    Simple(String),
    /// `:state(<ident>)`（HTML §custom-state-pseudo-class，k211）：元素
    /// CustomStateSet（elementInternals.states）含该 ident 时匹配。值为**转义
    /// 消解后**的 ident（tokenizer 已解码 `\(escaped\ state` → `(escaped state`）；
    /// 序列化面由消费方按 [`crate::serialize_css_ident`] 重转义还形。
    /// https://html.spec.whatwg.org/multipage/custom-elements.html#custom-state-pseudo-class
    State(String),
    /// `:not()` 选择器。
    Not(Vec<Selector>),
    /// `:is()` 选择器。
    Is(Vec<Selector>),
    /// `:where()` 选择器。
    Where(Vec<Selector>),
    /// `:has()` 选择器。
    Has(Vec<Selector>),
    /// `:nth-child()` 选择器。
    NthChild(NthPattern),
    /// `:nth-last-child()` 选择器。
    NthLastChild(NthPattern),
    /// `:nth-child(an+b of S)` 选择器（Selectors L4，`of` 选择器列表过滤计数的兄弟）。
    NthChildOf(NthPattern, Vec<Selector>),
    /// `:nth-last-child(an+b of S)` 选择器（Selectors L4）。
    NthLastChildOf(NthPattern, Vec<Selector>),
    /// `:nth-of-type()` 选择器。
    NthOfType(NthPattern),
    /// `:nth-last-of-type()` 选择器。
    NthLastOfType(NthPattern),
    /// `:lang()` 选择器（CSS Selectors L4 §14：逗号分隔语言范围列表，支持 BCP 47 通配符 `*`）。
    Lang(Vec<String>),
    /// `:dir()` 选择器（参数为 `ltr`/`rtl`，归一化为小写）。
    Dir(String),
    /// `:host` 伪类（CSS Scoping §3，https://drafts.csswg.org/css-scoping/#host-selector）：
    /// 匹配 shadow host 元素。`None` = 无参形式；`Some` = `:host(<compound-selector>)`
    /// 限定形态（spec 语法单化合物选择器，解析期强制单化合物、非组合器链）。
    /// 特异性 = 伪类 (0,1,0) + 参数（见 `selector::specificity`）。
    Host(Option<Vec<Selector>>),
    /// `:host-context(<compound-selector>)` 伪类（CSS Scoping §4）：host 且 light
    /// 域祖先链（穿出 shadow 边界上行）任一祖先匹配参数时命中。同 `:host()` 强制
    /// 单化合物参数。
    HostContext(Vec<Selector>),
}

/// nth 函数的模式（如 `2n+1`、`odd`、`even`、`3`）。
#[derive(Debug, Clone)]
pub struct NthPattern {
    /// 系数 `a`（在 `an+b` 中）。
    pub a: i32,
    /// 偏移 `b`（在 `an+b` 中）。
    pub b: i32,
}

/// 伪元素选择器。
#[derive(Debug, Clone)]
pub enum PseudoElementSelector {
    /// 标准伪元素（如 `::before`、`::after`）。
    Standard(String),
    /// R4262（CSS Overflow 5 §scroll-buttons）：函数伪元素 `::scroll-button(<arg>)`。
    /// arg 为滚动方向关键字（block-start/block-end/inline-start/inline-end/*/up/down/
    /// left/right/top/bottom，已归一化小写）。matcher 以 `"name(arg)"` 复合键匹配。
    Functional {
        /// 伪元素名（当前仅 `scroll-button`）。
        name: String,
        /// 方向关键字或 `*` 通配（已归一化小写）。
        arg: String,
    },
    /// `::slotted(<compound-selector>)`（45 号 shadow-dom-rendering M2，CSS Shadow §3.2.4，
    /// https://drafts.csswg.org/css-shadow-1/#slotted-pseudo）：slot 分配内容伪元素。
    /// 参数为单化合物选择器（解析期强制）；`:has` 可入参（csswg-drafts#10586 后形态，
    /// slotted-has-001..004 实证）。特异性 = 伪元素 (0,0,1) + 参数（`selector::specificity`）。
    /// 匹配语义：`::slotted` 子类所在化合物匹配 slot 元素，参数匹配 slot 的已分配元素，
    /// 前缀组合子沿 flat tree（slot → shadow host → …）上行——由 style-system slotted
    /// 段收集器消费；常规匹配路径恒不匹配（同 `:host` 族分道模式）。
    Slotted(Box<CompoundSelector>),
    /// `::part(<ident-list>)`（CSS Shadow Parts §3.2.2，
    /// https://drafts.csswg.org/css-shadow-parts/#part）：shadow 树内元素 `part`
    /// 属性名单伪元素。参数为空白分隔的非空 ident 列表（解析期强制，已归一化
    /// 小写）；元素 `part` 属性任一 token 命中名单即匹配。特异性 = 伪元素 (0,0,1)
    ///（`selector::specificity` 兜底臂）。匹配语义：`::part` 子类按名单匹配 part
    /// 元素自身（`matches_subclass` Part 臂）；`::part(x)::before` 族缀后伪元素
    /// 经剥尾框架（`selector_tail_for_pseudo` + `matches_selector`）走伪元素收集。
    /// `exportparts` 跨树转发不在本面（FIXME(k133+)：转发名单解析）。
    Part {
        /// 名单（空白分隔 ident，≥1，已归一化小写）。
        names: Vec<String>,
    },
}

// ── @supports ─────────────────────────────────────────────────────────

/// @supports 规则。
///
/// 格式：`@supports (<条件>) { <规则> }`
#[derive(Debug, Clone)]
pub struct SupportsRule {
    /// 条件。
    pub condition: SupportsCondition,
    /// 条件为真时应用的规则列表。
    pub rules: Vec<Rule>,
}

/// @supports 条件。
#[derive(Debug, Clone, PartialEq)]
pub enum SupportsCondition {
    /// 属性值测试：`(property: value)`。
    Property(String, String),
    /// decl 原文形属性测试：括号内 decl 文本非规范 `p: v` 形（冗余空格等）时
    /// 落此——序列化保原文逐字（CSSOM conditionText 保留 token 原文，driving:
    /// sct 页 `(color : red) or ( color:blue )` 钉原文形，k311）；求值按原文
    /// 冒号切分（trim 后与 [`SupportsCondition::Property`] 同语义）。
    RawProperty(String),
    /// 选择器测试：`selector(<selector>)`。
    Selector(String),
    /// 字体格式测试：`font-format(<font-format>)`（CSS Fonts 4 §11.1）。
    FontFormat(String),
    /// 字体技术测试：`font-tech(<font-tech>)`（CSS Fonts 4 §11.2）。
    FontTech(String),
    /// at-rule 测试：`at-rule(@name)`（CSS Conditional 5 §supports-at-rule）。
    /// 存 decoded at-keyword 标识符（转义已解码、不含 `@`）——canonical 序列化
    /// 经 [`crate::tokenizer::escape_css_ident`] 重编码。
    /// driving: wptfyi-css at-supports-at-rule-serialization 26F。
    AtRule(String),
    /// 逻辑与：`<cond1> and <cond2>`。
    And(Vec<SupportsCondition>),
    /// 逻辑或：`<cond1> or <cond2>`。
    Or(Vec<SupportsCondition>),
    /// 逻辑非：`not <cond>`。
    Not(Box<SupportsCondition>),
    /// 通用括号：`( <any-value> )` 非合法 condition/feature 时为 general-enclosed，
    /// 恒求值为 false（CSS Conditional §7）。如 `(@page)`、`()`。
    GeneralEnclosed(String),
    /// 函数形 general-enclosed：`<function-token> <any-value>? )`（CSS Conditional
    /// §7 general_enclosed 的函数产生式——`func()`/`func(x)`/`an-extension(...)`
    /// 等裸未知函数，非 selector()/font-*/at-rule() 已知谓词）。恒求值 false。
    /// 序列化直连原文（函数形自身带括号，不外加包裹）——driving: sct 页
    /// `func()`/`func(x)` 钉 conditionText 原文形（k310）。
    GeneralFunction(String),
    /// 括号层级保留：`((X))`/`(())` 等嵌套括号形——内层递归结果的显式包裹
    /// （剥层会在 canonical 序列化时丢层级，k310 前形 `((x))`→canon `(x)`）。
    /// 求值透传（与内层恒等）。
    /// https://drafts.csswg.org/css-conditional-3/#supports-condition
    Parens(Box<SupportsCondition>),
}

// ── @container ──────────────────────────────────────────────────────

/// @container 规则。
///
/// 格式：`@container <name>? (<条件>) { <规则> }`
#[derive(Debug, Clone)]
pub struct ContainerRule {
    /// 容器名称（可选）。
    pub name: Option<String>,
    /// 容器查询条件。
    pub condition: ContainerCondition,
    /// 额外条件（css-conditional-5 §container-queries：逗号分隔的多条件 = OR，
    /// 任一为真即应用。`@container (width < 75px), (width > 150px)` 的第二段起存此）。
    pub extra_conditions: Vec<ContainerCondition>,
    /// 条件为真时应用的规则列表。
    pub rules: Vec<Rule>,
}

/// @container 条件。
#[derive(Debug, Clone, PartialEq)]
pub enum ContainerCondition {
    /// 基于尺寸的查询：`size(<条件>)` 或直接 `(<条件>)`。
    Size(ContainerSizeCondition),
    /// 基于 inline-size 的查询：`inline-size(<条件>)`。
    InlineSize(ContainerSizeCondition),
    /// 基于 style 的查询：`style(<property>)` / `style(<property>: <value>)`，可带
    /// `not` 前缀（css-conditional-5 §container style queries）。
    ///
    /// R4582 廉价子切片：非注册自定义属性（`--*`）的**串等值**求值（token 序列
    /// 空白折叠比较）。注册属性（@property syntax typed）的计算值等值（如
    /// `<color>` 跨色彩空间等值需 css-color-4）未支持——求值端对非 `--` 属性恒
    /// false（unknown → 不应用，规范行为）。
    Style {
        /// 被查询的属性名（`--bar` 或注册属性名）。
        property: String,
        /// 期望值（`style(--bar)` 无值形式 = 属性已设置即真）。
        value: Option<String>,
        /// `not style(...)` 前缀否定。
        negated: bool,
    },
    /// `not (...)` 前缀否定（css-contain-3 §container queries 尺寸条件 not 形；
    /// `not style(...)` 由 Style 变体自带 negated 字段承载，不经本变体）。
    /// （driving: css-mixins @function 体条件组 Nested @container。）
    Not(Box<ContainerCondition>),
    /// 逻辑组合 `(<a> and <b>)`（css-contain-3 §container queries：size 条件
    /// 间/style 条件间 `and` 连接，n 元链左结合拆 Pair；两半递归容器条件——
    /// 嵌套括号形天然支持）。同型禁混（size-and-style）由解析端拆分臂保证。
    /// （driving: css-mixins @function 体条件组复合尺寸臂。）
    And(Box<ContainerCondition>, Box<ContainerCondition>),
    /// 逻辑组合 `(<a> or <b>)`（css-contain-3 §container queries：条件级 `or`
    /// 关键字连接——优先级低于 `and`（or 为顶层组合符，and 绑定更紧），两半
    /// 递归容器条件。规则级逗号形/OR 已由 `extra_conditions` 承载，本变体承载
    /// 括号内嵌套 `or`（driving: at-container-parsing `((a)) or (not ((a)))`
    /// 恒真对与 `((a) or (b))` 嵌套形）。k160。
    Or(Box<ContainerCondition>, Box<ContainerCondition>),
    /// 带段名条件（css-conditional-5 §container-queries：逗号列表每段可带独立
    /// `<container-name>`——`(width), name (height)` 的第二段。规则级 `name`
    /// 字段恒持首段名（CSSContainerRule.containerName 读面），非首段段名由本
    /// 变体承载：求值端以段名覆盖 rule_name 递归（style() 域按段名查链上具名
    /// 容器），序列化段名直排条件文本。k160 修订。
    Named(String, Box<ContainerCondition>),
    /// 恒真条件——name-only 形 `@container name {}`（css-contain-3：
    /// `<container-name>` 后无条件 = 恒真查询，仅要求该名容器存在——存在性由
    /// 求值端 ctx 装配门承载）。k160。
    True,
    /// general-enclosed 未知条件（css-conditional-5 §container-queries：
    /// `<general-enclosed>` = 语法可保留但语义未知的括号块/函数块，如
    /// `(asdf)`、`(color)`、`foo(width)`、`size(grid)`——规则**合法保留**，
    /// 求值恒 false（unknown 永不匹配，`not unknown` 亦然）。存原文（无外层
    /// 括号）供序列化回卷。k160。
    Unknown(String),
    /// style() Range 数学比较叶（css-conditional-5 `<style-test>` range 形，
    /// css-values-4 §10.3 数学比较——`style(5 >= 3)`/`style(--x >= --y)`/
    /// `style(10px <= 10px < 11px)` 双操作符链。片段存原文供序列化回卷；
    /// 操作数求值（字面量/`--custom`/`var()`/`calc()`/`env()`）在求值端。
    /// k164。
    StyleRange {
        /// 左操作数原文（dimension/number 字面量、`--custom`、`var(...)`、
        /// `calc(...)`、`env(...)`）。
        left: String,
        /// 操作符链（1 或 2 个——css-values-4 数学比较至多双 op 源序链：
        /// `<`/`>`/`<=`/`>=`/`=`）。
        ops: Vec<String>,
        /// 右操作数原文（与 ops 等长——单 op 1 个、双 op 链 2 个）。
        rights: Vec<String>,
        /// `not` 前缀否定（style-query not 形经 parse 递归下翻）。
        negated: bool,
    },
}

/// 容器尺寸条件。
///
/// 支持格式如 `(min-width: 400px)`、`(width > 300px)`、`(max-width: 800px)`。
/// 也支持范围语法如 `(200px <= width <= 500px)`。
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ContainerSizeCondition {
    /// 查询的特征名（如 `min-width`、`width`、`max-width`、`inline-size`、`block-size`）。
    pub feature: String,
    /// 比较值。
    pub value: String,
    /// 比较运算符（如 `>`、`>=`、`<`、`<=`）。为 None 时表示冒号语法（min-width: 400px）。
    pub operator: Option<String>,
    /// 范围查询的下界（如 `200px <= width <= 500px` 中的 `200px`）。
    pub range_min: Option<String>,
    /// 范围查询的上界（如 `200px <= width <= 500px` 中的 `500px`）。
    pub range_max: Option<String>,
    /// 双比较符链的规范源序文本（k160 修订：`100px < width < 200px` 源序保形——
    /// 上游 conditionText 序列化保留**原方向原操作符**（仅空白规范化＋特征名
    /// 小写），升/降链均不换 min/max 回卷。空 = 非 2-op 链形。driving:
    /// at-container-serialization `(10px < width < 100px)`/`(100px>WIDTH>10px)`。
    pub range_text: Option<String>,
}

/// @position-try 规则（CSS Anchor Positioning §position-try-fallbacks）。
///
/// 格式：`@position-try --pf { top: 10px; left: anchor(right); }`
/// 块体为描述符声明列表（声明级解析保留原文序与原值文本；描述符白名单
/// （inset/margin/size/self-alignment/position-anchor/position-area 族）校验归
/// CSSOM 面（CSSPositionTryDescriptors）与 cascade 应用面，解析层不裁剪）。
#[derive(Debug, Clone)]
pub struct PositionTryRule {
    /// 坓名（custom ident；转义已由 tokenizer 解码——序列化面按
    /// cssom-1 §serialize-an-identifier 重新转义）。
    pub name: String,
    /// 描述符声明列表（原文序）。
    pub declarations: Vec<Declaration>,
}

/// T79 账外域仪拍：样式表 AST 常驻字节估算（env 门测量读数，非行为路径）。
impl Stylesheet {
    /// 常驻字节估算：规则向量槽位（`capacity × size_of::<Rule>()`，枚举
    /// inline payload 含于槽位）+ 主导变体堆面走查（Style/At/Keyframes/Layer/
    /// Import/FontFace/Supports 的声明串、嵌套规则递归）。Selector/条件 AST
    /// 内嵌串与低频变体（FontFeatureValues/Page/Property/CounterStyle/
    /// PositionTry）内嵌堆面不计——估算服务域级归因（MB 量级排序），非
    /// allocator 级精确核算。
    pub fn estimated_resident_bytes(&self) -> u64 {
        rule_vec_bytes(&self.rules)
    }
}

/// 规则向量堆面估算（[`Stylesheet::estimated_resident_bytes`] 内部走查）。
fn rule_vec_bytes(rules: &Vec<Rule>) -> u64 {
    fn vec_cap<T>(v: &Vec<T>) -> u64 {
        (std::mem::size_of::<T>().saturating_mul(v.capacity())) as u64
    }
    fn decl_bytes(decls: &Vec<Declaration>) -> u64 {
        vec_cap(decls).saturating_add(
            decls
                .iter()
                .map(|d| d.property.len() as u64 + d.value.len() as u64)
                .sum::<u64>(),
        )
    }
    let mut total: u64 = vec_cap(rules);
    for rule in rules {
        match rule {
            Rule::Style(r) => {
                total = total
                    .saturating_add(vec_cap(&r.selectors))
                    .saturating_add(decl_bytes(&r.declarations));
            }
            Rule::At(r) => {
                total = total
                    .saturating_add(r.name.len() as u64)
                    .saturating_add(r.prelude.len() as u64);
                if let AtRuleBody::Block(nested) = &r.body {
                    total = total.saturating_add(rule_vec_bytes(nested));
                }
            }
            Rule::Keyframes(r) => {
                total = total.saturating_add(r.name.len() as u64 + vec_cap(&r.keyframes));
                for block in &r.keyframes {
                    total = total
                        .saturating_add(vec_cap(&block.selectors))
                        .saturating_add(decl_bytes(&block.declarations));
                }
            }
            Rule::Layer(r) => {
                total = total
                    .saturating_add(r.name.len() as u64)
                    .saturating_add(rule_vec_bytes(&r.rules));
            }
            Rule::Import(r) => {
                total = total.saturating_add(r.url.len() as u64 + vec_cap(&r.media_queries));
                for q in &r.media_queries {
                    total = total.saturating_add(q.len() as u64);
                }
            }
            Rule::FontFace(r) => {
                total = total
                    .saturating_add(r.family.len() as u64)
                    .saturating_add(vec_cap(&r.sources))
                    .saturating_add(vec_cap(&r.unicode_ranges));
                for s in &r.sources {
                    total = total.saturating_add(s.len() as u64);
                }
            }
            Rule::Supports(r) => {
                total = total.saturating_add(rule_vec_bytes(&r.rules));
            }
            Rule::Container(r) => {
                total = total.saturating_add(r.name.as_ref().map_or(0, |s| s.len() as u64));
            }
            // FontFeatureValues/Page/Property/CounterStyle/PositionTry：inline
            // payload 已含于向量槽位，内嵌堆面不计（见 impl 注记）。
            _ => {}
        }
    }
    total
}

#[cfg(test)]
mod t79_stylesheet_readings_tests {
    use super::*;

    /// 解析后的 AST 字节读数为正，且含声明串与嵌套 @media 递归面。
    #[test]
    fn parsed_stylesheet_resident_bytes_positive() {
        let css = "p { color: red; margin: 0 } @media screen { div { color: blue } }";
        let sheet = crate::Parser::parse_stylesheet(css);
        let bytes = sheet.estimated_resident_bytes();
        assert!(bytes > 0, "parsed stylesheet should report resident bytes");
        // 空表零读数。
        assert_eq!(crate::Stylesheet { rules: Vec::new() }.estimated_resident_bytes(), 0);
    }
}
