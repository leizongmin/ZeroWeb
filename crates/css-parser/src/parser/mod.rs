//! CSS 语法解析器。
//!
//! 将 token 流（来自 [`Tokenizer`](crate::Tokenizer)）转换为 CSS AST。

use crate::ast::*;
use crate::tokenizer::{Token, Tokenizer};
use std::fmt::Write as _; // write! 直接写目标 String，免 format! 中间分配

mod at_rules;
mod function_prelude;
mod helpers;
mod mixins;
pub(crate) mod property_validate;
pub use at_rules::split_top_level_commas;
pub use at_rules::split_top_level_semicolons;
pub use at_rules::strip_css_comments;
pub use helpers::{resolve_page_margin_px, resolve_page_size_px};
/// k116 跨 crate 导出桥：`mod mixins` 私有（内部类型 `pub(super)` 不外泄），
/// 聚合载体经本层 `pub use` 提升（lib.rs `pub use parser::MixinDefs`）。
pub use mixins::MixinDefs;
use mixins::{MixinDef, MixinFrame, MixinRegistry, Mx, expand_apply};
pub use property_validate::syntax_string_content;

/// CSS 解析器。
///
/// 消费 `Tokenizer` 产生的 token 流，构建 CSS AST。
pub struct Parser<'a> {
    /// Token 流。
    tokens: &'a mut Vec<Token>,
    /// 当前位置。
    pos: usize,
    /// R3757（CSS Namespaces 3 §5）：本样式表内 `@namespace` 前缀注册表（prefix → URL）。
    /// 空前缀 = default namespace。解析 `prefix|name` 选择器时查此表：未注册前缀使
    /// 整条选择器非法（CSS Namespaces §3.4）。
    namespace_prefixes: std::collections::HashMap<String, String>,
    /// R3758（CSS Namespaces 3 §5 + CSS Conditional 3 §contents-of）：样式表序言是否已
    /// 结束（已出现样式规则或 @supports 等非前置 at-rule）。序言结束后的 @namespace
    /// 整条无效——消耗但不注册。
    namespace_prologue_ended: bool,
    /// 当前嵌套样式规则深度（`parse_style_rule_structure(nesting=true)` 递归层）。
    /// 与 [`MAX_NESTING_STYLE_RULE_DEPTH`] 配合约束 desugar 叉乘的单选择器累计长度
    ///（深度帽管长度，[`MAX_DESUGARED_SELECTORS`] 管每层数量——fuzz timeout-8480a917
    /// 实证仅有数量预算时深层链仍可到秒级）。
    style_rule_depth: usize,
    /// 声明属性名大小写保形门（默认 false = keyword 归一小写；css-syntax-3
    /// 关键字 ASCII 大小写不敏感）。`@font-feature-values` 值名是 custom-ident
    ///——大小写显著（`Håkon` ≠ `håkon`，css-fonts-4 §font-feature-values +
    /// wpt serialization 钉），消费窗口内置 true 保原书写形。
    preserve_decl_case: bool,
    /// k113（css-mixins-1 §mixin-rule）：`@mixin` 定义收集器。仅双程门 pass 1 为
    /// Some（全表收集构建注册表）；pass 2 与单程路径为 None（零额外工作）。
    /// 无效定义不注册（早定义保留）。机制见 [`mixins`]。
    collect_mixins: Option<std::collections::HashMap<String, MixinDef>>,
    /// k116 跨表聚合源序（文档序表位次；单表路径恒 0）——`@mixin` 收集注册
    /// 时的 [`MixinDef::order`] 值，同名晚序聚合定义不被早序收集覆盖。
    mixin_order: u32,
    /// k117 当前收集上下文的级联层 rank（css-cascade-5；[`MixinDef::UNLAYERED`]
    /// = 顶层）。`@layer` 块体内收集的 `@mixin` 携层 rank 参与裁决；进入块前
    /// 保存、退出后恢复。仅收集模式有实效。
    collect_layer: u32,
    /// k117 本 pass 级联层序登记表（名字按声明/首现序；rank = 位次）。pass-1
    /// 预填跨表累积前序，`run_mixin_collect_pass` 结束回写聚合载体。k128 匿名
    /// 层（`@layer { }`）以确定性合成名占位（[`Self::anon_layer_seq`] 计数）。
    layer_seq: Vec<String>,
    /// k128 本表匿名层块出现序计数（1 起）——合成哨兵名
    /// `\u{0}anon{mixin_order}:{n}` 的块序分量。pass-1/pass-2 同输入同序同名
    /// → 层序表判重命中＝rank 一致；跨表以 `mixin_order` 隔离不撞名。
    anon_layer_seq: u32,
}

/// 未编译的样式规则（CSS 嵌套中间结构）。
///
/// 解析阶段保留嵌套子规则为树形（父级选择器此时未知），由
/// `Parser::compile_parsed_style_rule` 自顶向下线程父级后展平为扁平 `Vec<Rule>`。
struct ParsedStyleRule {
    selectors: Vec<Selector>,
    declarations: Vec<Declaration>,
    nested: Vec<ParsedStyleRule>,
    /// 嵌套 @规则（@media/@supports/@layer 等）：body 以 token 形式保留，编译时相对
    /// 父级重父化（合成 `&` 规则包裹 body 后编译）。
    nested_at: Vec<ParsedAtRule>,
}

/// 未编译的嵌套 @规则（CSS 嵌套中间结构）。
///
/// body 以原始 token 序列保留——编译时用 `consume_style_block_with_nesting` 在子 Parser
/// 上重解析为 `(decls, nested)`，合成 `ParsedStyleRule{ selectors:[&], decls, nested }` 相对
/// 父级编译（body 内裸声明 → 隐式 `& { ... }` → 父级；body 内嵌套规则 → 相对父级），
/// 再包裹回对应 @规则变体。
enum ParsedAtRule {
    /// @media / 通用块 @规则（@container 等下游非 media 的通用 AtRule 被忽略 = 无回归）。
    GenericBlock {
        name: String,
        prelude: String,
        body: Vec<Token>,
    },
    /// @supports：已解析条件 + body tokens。
    Supports {
        condition: SupportsCondition,
        body: Vec<Token>,
    },
    /// @layer：层名（可为空=匿名层）+ body tokens。
    Layer { name: String, body: Vec<Token> },
    /// @container：已解析 prelude（ContainerRule.rules 空）+ 原始 body tokens
    ///（R4582：嵌套 @container——`.a { @container ... {} }` CSS 嵌套语法——旧实现落
    /// GenericBlock 被求值端忽略，整条规则无效）。body 在编译期相对父选择器去糖。
    Container(crate::ast::ContainerRule, Vec<Token>),
    /// 语句式 @规则（无块，如嵌套 @import）：原样输出。
    Statement { name: String, prelude: String },
    /// k113（css-mixins-1 §apply-rule）：嵌套 `@apply`——语句形 `@apply --m();`
    /// （contents=None）或块形 `@apply --m { contents }`。registry 命中时编译期
    /// 展开（见 [`mixins::expand_apply`]）；未命中/跳过路径输出与旧 Statement /
    /// GenericBlock 路径逐字节相同。
    Apply {
        name: String,
        prelude: String,
        contents: Option<Vec<Token>>,
    },
}

/// 构造表示 `&`（嵌套选择器）的单化合物选择器，用于嵌套 @规则 body 的合成包裹。
fn amp_selector() -> Selector {
    Selector {
        complex: ComplexSelector {
            parts: vec![(
                CompoundSelector {
                    type_selector: None,
                    subclass_selectors: vec![SubclassSelector::Nesting],
                },
                None,
            )],
        },
    }
}

/// 构造表示 `:scope` 的选择器（顶层 `&` 的去糖目标；文档样式表中 `:scope` ≡ `:root`）。
fn scope_selector() -> Selector {
    Selector {
        complex: ComplexSelector {
            parts: vec![(
                CompoundSelector {
                    type_selector: None,
                    subclass_selectors: vec![SubclassSelector::PseudoClass(PseudoClassSelector::Simple(
                        "scope".to_string(),
                    ))],
                },
                None,
            )],
        },
    }
}

/// 复杂选择器是否含 `&`（化合物级 `SubclassSelector::Nesting`，或 :is/:not/:where/:has
/// 参数内嵌套）。
fn complex_contains_amp(complex: &ComplexSelector) -> bool {
    for (compound, _) in &complex.parts {
        if compound
            .subclass_selectors
            .iter()
            .any(|s| matches!(s, SubclassSelector::Nesting))
        {
            return true;
        }
        for sub in &compound.subclass_selectors {
            if let SubclassSelector::PseudoClass(pc) = sub {
                let list: Option<&Vec<Selector>> = match pc {
                    PseudoClassSelector::Is(l)
                    | PseudoClassSelector::Not(l)
                    | PseudoClassSelector::Where(l)
                    | PseudoClassSelector::Has(l) => Some(l),
                    _ => None,
                };
                if let Some(list) = list {
                    if list.iter().any(|s| complex_contains_amp(&s.complex)) {
                        return true;
                    }
                }
            }
        }
    }
    false
}

/// 选择器列表中是否存在「`&` 出现在 `:has()` 参数内」——unsupported 相对选择器 + `&`
/// 嵌套（如 `:has(> &)`），其去糖需专门处理相对选择器隐式主题，v1 跳过（零回归）。
fn selectors_have_amp_inside_has(selectors: &[Selector]) -> bool {
    selectors.iter().any(|s| complex_has_amp_inside_has(&s.complex))
}

/// 选择器列表中是否含伪元素（`::before` 等）——用于 :is/:where/:not/:has 参数校验。
/// CSS Selectors L4：这些 functional pseudo-class 参数不得含伪元素，含则整函数
///（连同所在选择器）非法（contextually invalid，非 forgiving-skip）。
/// driving: contextually-invalid-selectors-002 `:is(*, ::before)`。
fn selectors_contain_pseudo_element(selectors: &[Selector]) -> bool {
    selectors.iter().any(|s| {
        s.complex.parts.iter().any(|(c, _)| {
            c.subclass_selectors
                .iter()
                .any(|sub| matches!(sub, SubclassSelector::PseudoElement(_)))
        })
    })
}

/// 递归检测复杂选择器内 `:has()` 参数是否含 `&`。
fn complex_has_amp_inside_has(complex: &ComplexSelector) -> bool {
    for (compound, _) in &complex.parts {
        for sub in &compound.subclass_selectors {
            if let SubclassSelector::PseudoClass(PseudoClassSelector::Has(list)) = sub {
                if list.iter().any(|s| complex_contains_amp(&s.complex)) {
                    return true;
                }
            }
        }
    }
    false
}

/// 嵌套 desugar 选择器列表预算。嵌套规则逐层与父级列表做叉乘（`parent × nested`），
/// 深链 + 宽列表的病态输入会指数放大叉乘结果（内存/时间双爆——fuzz_css_parser
/// timeout-e33b1829 定位：280 字节输入 2^k 级放大至 35GB/OOM）。css-nesting-1
/// Security Considerations 允许实现对此类组合设上限。超限**整条规则丢弃**（返回空
/// 列表；`compile_parsed_style_rule` 对空 `own` 本就丢弃规则，子嵌套拿空父级连锁
/// 为空），不做部分截断（部分应用无规范语义）。
pub(crate) const MAX_DESUGARED_SELECTORS: usize = 256;

/// 嵌套样式规则深度上限。仅管每层数量不够：深链使单个选择器的 parts 链累计变长，
/// desugar 的单次 `prepend_descendant`/`substitute_amp` 成本 O(累计长度)，数量预算
/// 下仍可到秒级（fuzz timeout-8480a917 实证）。规范同款策略：Blink 的 CSS 嵌套
/// 解析亦设最大嵌套深度。超深的嵌套规则**整条按畸形处理**（不消费，由调用方
/// `skip_malformed_qualified_rule` 恢复）。
pub(crate) const MAX_NESTING_STYLE_RULE_DEPTH: usize = 16;

/// 将选择器列表相对父级列表去糖（CSS 嵌套 compile 算法）。
///
/// - 含 `&`：顶层（parent=None）替换为 `:scope`；嵌套替换为各父级化合物（交叉积）。
/// - 不含 `&` 且 parent=Some：隐式嵌套——`父级 后代 本选择器`（交叉积）。
/// - 不含 `&` 且 parent=None：顶层独立，原样返回。
fn desugar_selectors(selectors: &[Selector], parent: Option<&[Selector]>) -> Vec<Selector> {
    let mut out = Vec::new();
    for sel in selectors {
        let has_amp = complex_contains_amp(&sel.complex);
        if has_amp {
            let parents: Vec<Selector> = match parent {
                Some(p) => p.to_vec(),
                None => vec![scope_selector()],
            };
            for p in &parents {
                if let Some(d) = substitute_amp(&sel.complex, &p.complex) {
                    out.push(Selector { complex: d });
                }
            }
        } else if let Some(parents) = parent {
            for p in parents {
                out.push(prepend_descendant(&p.complex, &sel.complex));
            }
        } else {
            out.push(sel.clone());
        }
        // 预算守卫：超限整条丢弃。放每轮 sel 后（而非 push 处）使 inductive 界成立——
        // 父级 ≤ 预算（上游同此守卫），单 sel 最多再扩 parent.len()，循环末统一裁决。
        if out.len() > MAX_DESUGARED_SELECTORS {
            return Vec::new();
        }
    }
    out
}

/// 隐式嵌套：`parent 后代 nested`。父级末化合物的组合器改为 Descendant（链接嵌套首化合物）。
fn prepend_descendant(parent: &ComplexSelector, nested: &ComplexSelector) -> Selector {
    let mut parts = parent.parts.clone();
    if let Some(last) = parts.last_mut() {
        last.1 = Some(Combinator::Descendant);
    } else {
        return Selector {
            complex: nested.clone(),
        };
    }
    parts.extend(nested.parts.iter().cloned());
    Selector {
        complex: ComplexSelector { parts },
    }
}

/// 单个复杂选择器的 parts 数上限。`substitute_amp` 对每个 `&` 化合物摊开整个
/// 父级 parts——`>&>&>&` 型病态选择器带 k 个 `&` 时输出 = k × 父级长度，在单条
/// 选择器内部乘法放大（fuzz timeout-ab8296ea：86 字节 `>&,{&{` 汤单次分配 640MB，
/// 数量/深度预算均按条数计数，管不到 parts 级）。超限丢弃该 (nested, parent) 组合
/// （返回 None → 上层跳过该父级），不做截断。
const MAX_SELECTOR_PARTS: usize = 256;

/// 把 `nested` 中每个 `&`（Nesting 化合物）替换为 `parent` 的化合物链，并递归处理
/// :is/:not/:where/:has 参数内的 `&`。组合器簿记：
/// - 父级内部组合器保留；
/// - `&` 化合物的**尾随**组合器转移到父级末化合物；
/// - `&` 化合物的**前导**组合器（在前一嵌套化合物上）自然指向父级首化合物，无需改。
fn substitute_amp(nested: &ComplexSelector, parent: &ComplexSelector) -> Option<ComplexSelector> {
    let mut new_parts: Vec<(CompoundSelector, Option<Combinator>)> = Vec::new();
    let last_parent_idx = parent.parts.len().saturating_sub(1);
    for (compound, comb) in &nested.parts {
        let has_nesting = compound
            .subclass_selectors
            .iter()
            .any(|s| matches!(s, SubclassSelector::Nesting));
        if has_nesting {
            for (pi, (p_compound, p_comb)) in parent.parts.iter().enumerate() {
                let merged = if pi == last_parent_idx {
                    merge_compound(p_compound, compound)
                } else {
                    p_compound.clone()
                };
                let use_comb = if pi == last_parent_idx { *comb } else { *p_comb };
                new_parts.push((merged, use_comb));
                if new_parts.len() > MAX_SELECTOR_PARTS {
                    return None;
                }
            }
        } else {
            // 无化合物级 `&`：但仍可能在 :is/:not/:where/:has 内 → 递归替换为 parent。
            let mut new_compound = compound.clone();
            for sub in &mut new_compound.subclass_selectors {
                if let SubclassSelector::PseudoClass(pc) = sub {
                    let list: Option<&mut Vec<Selector>> = match pc {
                        PseudoClassSelector::Is(l)
                        | PseudoClassSelector::Not(l)
                        | PseudoClassSelector::Where(l)
                        | PseudoClassSelector::Has(l) => Some(l),
                        _ => None,
                    };
                    if let Some(list) = list {
                        let mut new_list = Vec::new();
                        for inner in list.iter() {
                            if let Some(d) = substitute_amp(&inner.complex, parent) {
                                new_list.push(Selector { complex: d });
                            }
                        }
                        *list = new_list;
                    }
                }
            }
            new_parts.push((new_compound, *comb));
            if new_parts.len() > MAX_SELECTOR_PARTS {
                return None;
            }
        }
    }
    Some(ComplexSelector { parts: new_parts })
}

/// 合并父级末化合物与嵌套化合物的非 `&` 部分（用于 `&.cls` / `div&` / `&:is()`）。
///
/// 类型选择器优先取嵌套（`div&` 的 div），嵌套无则取父级；子类 = 父级子类 + 嵌套非-Nesting
/// 子类。两类型相异（如 `span&` 父级 `div`）的矛盾情形取嵌套类型（近似，罕见边角 defer）。
fn merge_compound(parent: &CompoundSelector, nested: &CompoundSelector) -> CompoundSelector {
    let type_selector = nested.type_selector.clone().or_else(|| parent.type_selector.clone());
    let mut subclass = parent.subclass_selectors.clone();
    for s in &nested.subclass_selectors {
        if !matches!(s, SubclassSelector::Nesting) {
            subclass.push(s.clone());
        }
    }
    CompoundSelector {
        type_selector,
        subclass_selectors: subclass,
    }
}

impl<'a> Parser<'a> {
    /// 创建新的解析器。
    pub fn new(tokens: &'a mut Vec<Token>) -> Self {
        Self {
            tokens,
            pos: 0,
            namespace_prefixes: std::collections::HashMap::new(),
            namespace_prologue_ended: false,
            style_rule_depth: 0,
            preserve_decl_case: false,
            collect_mixins: None,
            mixin_order: 0,
            collect_layer: MixinDef::UNLAYERED,
            layer_seq: Vec::new(),
            anon_layer_seq: 0,
        }
    }

    /// 从 CSS 文本解析完整的样式表。
    pub fn parse_stylesheet(input: &str) -> Stylesheet {
        Self::parse_stylesheet_with_mixins(input, &MixinDefs::new(), 0)
    }

    /// pass-1 收集循环（k113 双程门与 k116 [`MixinDefs::collect`] 共享）：预填
    /// `prefill`（外部聚合/空）后全表收集 `@mixin` 定义，带序注册裁决。
    fn run_mixin_collect_pass(
        tokens: &mut Vec<Token>,
        prefill: std::collections::HashMap<String, MixinDef>,
        order: u32,
        layer_prefill: Vec<String>,
    ) -> (std::collections::HashMap<String, MixinDef>, Vec<String>) {
        let mut collector = Parser::new(tokens);
        collector.mixin_order = order;
        collector.collect_mixins = Some(prefill);
        collector.layer_seq = layer_prefill;
        while !collector.is_eof() {
            collector.skip_whitespace();
            if collector.is_eof() {
                break;
            }
            let pos_before_rule = collector.pos();
            let produced = collector.consume_one_rule(None, false, None);
            if produced.is_empty() && collector.pos() == pos_before_rule {
                collector.advance();
            }
        }
        let defs = collector.collect_mixins.take().unwrap_or_default();
        let layer_seq = std::mem::take(&mut collector.layer_seq);
        (defs, layer_seq)
    }

    /// k116（css-mixins-1 跨样式表/导入域 `@apply` 可见性）：携**全文档聚合**
    /// `@mixin` 注册表解析一张表。`external` = 引擎 collect 站按文档序对各表
    /// 文本 [`MixinDefs::collect`] 聚合的产物（同名晚序胜）；`self_order` = 本表
    /// 文档序位次（本表定义注册序——晚序聚合定义不被本表覆盖）。单表路径
    ///（[`Parser::parse_stylesheet`]）＝空注册表＋order 0，逐位既有语义。
    ///
    /// https://drafts.csswg.org/css-mixins-1/#using-mixins
    pub fn parse_stylesheet_with_mixins(input: &str, external: &MixinDefs, self_order: u32) -> Stylesheet {
        let tokenizer = Tokenizer::new(input);
        let mut tokens: Vec<Token> = tokenizer.map(|s| s.token).collect();
        // 添加 EOF
        tokens.push(Token::Eof);

        // k113 双程门（css-mixins-1 §apply-rule 前向引用——`@apply` 可引用其后
        // 定义的 `@mixin`，driving: apply-within-mixin）：仅当输入含 `@apply`
        // 子串时 pass 1 先全表收集 `@mixin` 构建注册表（编译产物丢弃），pass 2
        // 携注册表展开；其余输入单程逐位不变（全部既有语料零触碰）。k116 起
        // pass 1 预填外部聚合注册表（跨表定义参与展开裁决——晚序保序）。
        let registry = if input.contains("@apply") {
            let (defs, _) = Self::run_mixin_collect_pass(
                &mut tokens,
                external.inner.clone(),
                self_order,
                external.layer_seq.clone(),
            );
            Some(MixinRegistry {
                defs,
                seq: std::cell::Cell::new(0),
                stack: std::cell::RefCell::new(Vec::new()),
            })
        } else {
            None
        };
        let empty_frames: &[MixinFrame] = &[];
        let mx: Mx = registry.as_ref().map(|r| (r, empty_frames));

        let mut parser = Parser::new(&mut tokens);
        // k128：正式 parse 同样预填跨表层序（pass-1 同源）——`@function`/
        // `@mixin` 构造携的 `collect_layer` rank 才是全局层序表位次（跨表
        // 同名裁决一致；单表路径 `external` 空＝零变）。k117 @mixin 聚合
        // 通道既有机制，@function 同源接入。
        parser.layer_seq = external.layer_seq.clone();
        let mut rules = Vec::new();

        while !parser.is_eof() {
            parser.skip_whitespace();
            if parser.is_eof() {
                break;
            }

            // 记录 consume_one_rule 前位置：若其返回空且未通过错误恢复前进，则强制
            // advance 一个保证进度；若已前进（如畸形规则恢复消耗了整段），不重复 advance
            // 以免跳过下一条合法规则的首 token（driving: matching-brackets-003）。
            let pos_before_rule = parser.pos();
            let produced = parser.consume_one_rule(None, false, mx);
            if produced.is_empty() && parser.pos() == pos_before_rule {
                parser.advance();
            }
            rules.extend(produced);
        }

        Stylesheet { rules }
    }

    // ── 内部方法 ────────────────────────────────────────────────

    /// 查看当前 token。
    fn peek(&self) -> &Token {
        self.tokens.get(self.pos).unwrap_or(&Token::Eof)
    }

    /// 前进到下一个 token。
    fn advance(&mut self) {
        self.pos += 1;
    }

    /// 是否到达末尾。
    fn is_eof(&self) -> bool {
        matches!(self.peek(), Token::Eof)
    }

    /// 当前位置（供调用方判断 `consume_one_rule` 等是否已通过错误恢复前进）。
    fn pos(&self) -> usize {
        self.pos
    }

    /// 跳过空白。
    fn skip_whitespace(&mut self) {
        while matches!(self.peek(), Token::Whitespace | Token::Comment(_)) {
            self.advance();
        }
    }

    /// 消耗一个规则，返回**编译并展平后**的规则列表（CSS 嵌套展开为多条顶层等价规则）。
    ///
    /// `parent = None` 用于顶层 / @规则块体内（规则独立，无嵌套父级；但选择器中的 `&`
    /// 仍按 `:scope` 去糖）。`parent = Some(...)` 用于嵌套样式规则的声明块内（隐式/显式
    /// 嵌套相对父级去糖）。当前嵌套样式规则的解析由 `consume_style_block_with_nesting`
    /// 构造 `ParsedStyleRule` 树后统一编译，本函数的样式分支仅处理 parent=None 的入口。
    /// `mx`：k113 编译期 `@mixin` 上下文（None = 无 `@apply` 展开通道；机制见
    /// [`mixins`]）。
    fn consume_one_rule(&mut self, parent: Option<&[Selector]>, in_block: bool, mx: Mx) -> Vec<Rule> {
        match self.peek().clone() {
            Token::AtKeyword(name) => {
                self.advance(); // @
                // 专用 at-rule 解析器。注意：这些解析器在条件/名解析失败时可能**中途**
                // 返回 None（未消费 body），故不能 early-return——须在 None 时消耗 at-rule
                // 残余（prelude + `{...}` 块），否则 body 会泄漏成顶层规则（CSS Syntax L3
                // consume_an_at_rule：at-rule 须消费全部 extent）。driving: matching-brackets-003
                // 前置 + @keyframes-no-name/missing-lbrace 不泄漏。
                let rule_opt = if name.eq_ignore_ascii_case("keyframes") {
                    self.consume_keyframes_rule().map(Rule::Keyframes)
                } else if name.eq_ignore_ascii_case("layer") {
                    self.consume_layer_rule(mx).map(Rule::Layer)
                } else if name.eq_ignore_ascii_case("import") {
                    // R3758（CSS Conditional §contents-of）：@import 仅序言有效。序言结束后
                    // 的 @import 整条无效——消耗但丢弃（fail.css 之类误置导入不得应用）。
                    if self.namespace_prologue_ended {
                        self.consume_import_rule();
                        return vec![];
                    }
                    self.consume_import_rule().map(Rule::Import)
                } else if name.eq_ignore_ascii_case("supports") {
                    self.consume_supports_rule(mx).map(Rule::Supports)
                } else if name.eq_ignore_ascii_case("container") {
                    self.consume_container_rule(mx).map(Rule::Container)
                } else if name.eq_ignore_ascii_case("font-face") {
                    // https://drafts.csswg.org/css-syntax-3/#consume-an-at-rule —— 无效
                    // at-rule 只丢弃自身 extent。@font-face 的两条 None 路径（无 `{` 时
                    // 已自行吃到 `;`/EOF；族名或 url() 源为空时 `{...}` 块已消耗完，
                    // 如 `src:local(...)`）都已在干净边界，不留残余——共享 None 分支的
                    // skip_malformed_qualified_rule 面向「中途失败未消费 body」的 at-rule，
                    // 这里再走会吞掉下一条合法规则（github.com marketing.css：
                    // MonaSansFallback src:local 使后邻 face 被吞）。故臂内自行收尾。
                    self.namespace_prologue_ended = true;
                    return match self.consume_font_face_rule() {
                        Some(r) => vec![Rule::FontFace(r)],
                        None => vec![],
                    };
                } else if name.eq_ignore_ascii_case("font-feature-values") {
                    self.consume_font_feature_values_rule().map(Rule::FontFeatureValues)
                } else if name.eq_ignore_ascii_case("page") {
                    self.consume_page_rule().map(Rule::Page)
                } else if name.eq_ignore_ascii_case("property") {
                    // 刀 ATP：@property 描述符有效门（property_validate）在
                    // consume_property_rule 内整条 extent 消费完后裁决，None 时规则
                    // 已在干净边界——共享 None 分支的 skip_malformed_qualified_rule
                    // 面向「中途失败未消费 body」的 at-rule，这里再走会把后一条
                    // 合法规则当残余吞掉（@font-face 臂同型；corpus cssom 页
                    // --vALId 隔离存活、ws 后邻被吞钉形，probe T8 直证）。臂内
                    // 自行收尾。
                    // https://drafts.css-houdini.org/css-properties-values-api-1/
                    self.namespace_prologue_ended = true;
                    return match self.consume_property_rule() {
                        Some(r) => vec![Rule::Property(r)],
                        None => vec![],
                    };
                } else if name.eq_ignore_ascii_case("counter-style") {
                    self.consume_counter_style_rule().map(Rule::CounterStyle)
                } else if name.eq_ignore_ascii_case("font-palette-values") {
                    // https://drafts.csswg.org/css-fonts-4/#font-palette-values-rule
                    // prelude 非法（非 custom ident）→ None 走链尾
                    // skip_malformed_qualified_rule 消耗整条 extent（@font-face
                    // 臂同型注释；wptfyi-css 刀 FONT-2 CSSOM 读回门）。
                    self.consume_font_palette_values_rule().map(Rule::FontPaletteValues)
                } else if name.eq_ignore_ascii_case("position-try") {
                    // https://drafts.csswg.org/css-anchor-position-1/#at-ruledef-position-try
                    // prelude 非法（非 custom ident）→ None 走链尾 skip_malformed_qualified_rule
                    // 消耗整条 extent（block 不泄漏成顶层规则）。
                    self.consume_position_try_rule().map(Rule::PositionTry)
                } else if name.eq_ignore_ascii_case("function") {
                    // css-mixins-1 §2.1 @function：prelude 非法（非双杠
                    // Function token / 体缺失）→ None 走链尾
                    // skip_malformed_qualified_rule 消耗整条 extent（@property
                    // 臂同型）。driving: wptfyi-css k109 custom-function 8 键
                    //（random-in-custom-function.tentative.html）。
                    // https://drafts.csswg.org/css-mixins-1/#function-rule
                    self.namespace_prologue_ended = true;
                    return match self.consume_function_rule() {
                        Some(r) => vec![Rule::Function(r)],
                        None => vec![],
                    };
                } else if name.eq_ignore_ascii_case("namespace") {
                    // R3757（CSS Namespaces 3 §5）：@namespace <prefix>? <url>; —— 注册前缀
                    // 到 Parser 状态供后续 `prefix|name` 选择器解析；规则本体不进入样式表
                    //（无消费方，等价通用 At 规则的忽略语义）。
                    // 注意须在 rule_opt 之外处理（返回 None 会触发下游 malformed 恢复，
                    // 把其后一条合法规则当残余吞掉）。
                    // R3758（CSS Namespaces 3 §5 + CSS Conditional 3 §contents-of）：
                    // @namespace 仅可出现在样式表序言（先于任何其他规则；仅 @charset/
                    // @import/@namespace 自身可前置）。序言结束（已出现样式规则或
                    // @supports/@media 等条件/其他 at-rule）后的 @namespace 整条无效——
                    // 消耗但不注册，否则后注册前缀使本应非法的 `prefix|name` 规则生效
                    //（driving: at-supports-045/at-media-003 的错位 `@namespace y` 使
                    // y|div 红规则按序胜出致 test1 红色）。
                    if self.namespace_prologue_ended {
                        // 序言结束：消耗语句但不注册（R3758 整条无效语义）。
                        self.consume_namespace_rule(false);
                        return vec![];
                    }
                    if !self.consume_namespace_rule(true) {
                        // 畸形 @namespace（缺 URL/缺 `;`）同样终结序言（其本身即非法规则）。
                        self.namespace_prologue_ended = true;
                    }
                    return vec![];
                } else if name.eq_ignore_ascii_case("mixin") {
                    // k113（css-mixins-1 §mixin-rule）：`@mixin` 注册表收集（仅双程
                    // pass 1 有实效，机制见 [`mixins`]）。输出保持今日 generic At 路径
                    // 逐字节（mixin-parsing CSSOM 红线：cssRules/cssText 面不变形）。
                    let extent_start = self.pos - 1; // AtKeyword token（上方 advance 已越过）
                    let rule = self.consume_at_rule(name.clone(), mx);
                    let extent_end = self.pos;
                    if extent_start < extent_end {
                        let span: Vec<Token> = self.tokens[extent_start..extent_end].to_vec();
                        self.collect_mixin_from_extent(&span);
                    }
                    // 与 generic 臂同型：非前置 at-rule 出现 → @namespace 序言结束。
                    self.namespace_prologue_ended = true;
                    return vec![Rule::At(rule)];
                } else {
                    // 通用 at-rule：consume_at_rule 内部循环到 `;`/`{block}`，总消费全部 extent，
                    // 不触发 fallback。
                    // R3758：非前置 at-rule（@media/@container 通用块等）出现 → @namespace
                    // 序言结束（@media { } 无条件体等畸形语句亦然——其本身即规则）。
                    if !matches!(
                        name.to_ascii_lowercase().as_str(),
                        "charset" | "import" | "namespace" | "layer"
                    ) {
                        self.namespace_prologue_ended = true;
                    }
                    return vec![Rule::At(self.consume_at_rule(name, mx))];
                };
                // R3758：@supports/@media/@layer 等非前置 at-rule 出现 → @namespace 序言结束
                //（@charset/@import/@namespace/@layer 之外的 at-rule 本身即规则）。
                if !matches!(name.to_ascii_lowercase().as_str(), "charset" | "import" | "layer") {
                    self.namespace_prologue_ended = true;
                }
                match rule_opt {
                    Some(r) => vec![r],
                    None => {
                        // 专用 at-rule 中途失败 → 消耗残余到 `;`/`{...}` 块/EOF，避免 body 泄漏。
                        self.skip_malformed_qualified_rule();
                        vec![]
                    }
                }
            }
            _ => {
                // R3758：样式规则出现 → @namespace 序言结束。
                self.namespace_prologue_ended = true;
                // 样式规则：选择器 + { 声明块（可能含嵌套）}。parse_style_rule_structure
                // 解析选择器与块结构；选择器非法或块缺失时返回 None，由调用方做畸形恢复。
                // 恢复按 qualified rule 规范语义（前奏到 `{`/EOF，`;`/`}` 不重同步）。
                match self.parse_style_rule_structure(parent.is_some()) {
                    Some(parsed) => Self::compile_parsed_style_rule(parsed, parent, mx),
                    None => {
                        self.skip_malformed_qualified_rule_spec(in_block);
                        vec![]
                    }
                }
            }
        }
    }

    /// CSS 嵌套 kill-switch（default-on）。`ZW_CSS_NESTING=0` 关闭 → 样式声明块不检测
    /// 嵌套规则（落 skip_malformed_declaration 丢弃，等价 R2260 前行为），保证零回归回退。
    fn nesting_enabled() -> bool {
        std::env::var("ZW_CSS_NESTING").as_deref() != Ok("0")
    }

    /// 解析样式规则结构：选择器列表 + `{` + 声明块（支持嵌套）+ `}`。
    ///
    /// `nesting=true` 时选择器按嵌套上下文解析（前导组合器注入 `&`）。返回未编译的
    /// `ParsedStyleRule` 树（嵌套子规则保留为树形），由 `compile_parsed_style_rule`
    /// 自顶向下线程父级选择器后展平。选择器非法或块缺失时返回 None（不消耗 `{`）。
    fn parse_style_rule_structure(&mut self, nesting: bool) -> Option<ParsedStyleRule> {
        // 深度帽：超限不消费直接 None，调用方守卫（`pos == pos_before`）触发
        // skip_malformed_qualified_rule 恢复，整体保持有界。
        if nesting {
            if self.style_rule_depth >= MAX_NESTING_STYLE_RULE_DEPTH {
                return None;
            }
            self.style_rule_depth += 1;
        }
        let result = self.parse_style_rule_structure_inner(nesting);
        if nesting {
            self.style_rule_depth -= 1;
        }
        result
    }

    fn parse_style_rule_structure_inner(&mut self, nesting: bool) -> Option<ParsedStyleRule> {
        let selectors = self.consume_selector_list(nesting)?;
        self.skip_whitespace();
        if !matches!(self.peek(), Token::LBrace) {
            // 畸形 qualified rule：选择器后非 `{`（driving: matching-brackets-003）。
            // 由调用方做 skip_malformed_qualified_rule 恢复。
            return None;
        }
        self.advance(); // {
        let (declarations, nested, nested_at) = self.consume_style_block_with_nesting();
        self.skip_whitespace();
        if matches!(self.peek(), Token::RBrace) {
            self.advance();
        }
        Some(ParsedStyleRule {
            selectors,
            declarations,
            nested,
            nested_at,
        })
    }

    /// 消耗规则列表直到 `}` / EOF（不消耗 `}`），用于 @media/@layer/@supports/@container
    /// 块体。内部用 `consume_one_rule(None, true)` 逐条解析并展平，含进度保证（避免死循环）。
    fn consume_rules_until_rbrace(&mut self, mx: Mx) -> Vec<Rule> {
        let mut rules = Vec::new();
        loop {
            self.skip_whitespace();
            if matches!(self.peek(), Token::RBrace | Token::Eof) {
                break;
            }
            let pos_before = self.pos();
            let produced = self.consume_one_rule(None, true, mx);
            if produced.is_empty() && self.pos() == pos_before {
                self.advance(); // 进度保证（畸形规则未前进时）
            }
            rules.extend(produced);
        }
        rules
    }

    /// 向前扫描（不消耗）判断当前位置是否起始一条嵌套规则（而非声明）。
    ///
    /// 判据：当前为 `@keyword`（嵌套 @规则）、`--` 前缀 Ident 后随 `:`（声明），或
    /// 在顶层 `}` / `;` / EOF 之前出现顶层 `{`。`(`/`[`/Function 计入嵌套深度——值内的
    /// `(...)`/`[...]` 块（如 `calc()`、属性值）中的 token 不误判。
    fn peek_starts_nested_rule(&self) -> bool {
        // 嵌套 @规则（`.a { @media print { ... } }`）由 `consume_nested_at_rule` 解析，
        // 编译时 body 相对父级重父化（`.a { @media { & {...} } }` → `@media { .a {...} }`）。
        if matches!(self.peek(), Token::AtKeyword(_)) {
            return true;
        }
        // 声明起始判别（刀 K276-DECLVAL）：当前为 `--` 前缀 Ident 且后随（跳过空白）
        // `:` → 声明而非嵌套规则。custom property 值是任意 token 流
        //（css-variables-1 §2 `<declaration-value>`），可含顶层 `{` 块与 `@keyword`
        //（如 `--t: { }`、`--t: @media {}`），下方 `{` 扫描判据对之失效——此前该形
        // 被误判为嵌套规则，声明整体丢失。仅限 `--` 前缀：普通 ident+`:`（如
        // `a:hover { }`）无法与声明区分，仍按嵌套规则处理，行为不变。
        // https://drafts.csswg.org/css-nesting-1/#parsing
        if let Token::Ident(name) = self.peek()
            && name.starts_with("--")
        {
            let mut j = self.pos + 1;
            while let Some(tok) = self.tokens.get(j) {
                match tok {
                    Token::Whitespace => j += 1,
                    Token::Colon => return false,
                    _ => break,
                }
            }
        }
        let mut depth: i32 = 0;
        let mut i = self.pos;
        while let Some(tok) = self.tokens.get(i) {
            match tok {
                Token::Eof => return false,
                Token::Semicolon | Token::RBrace if depth == 0 => return false,
                Token::LBrace if depth == 0 => return true,
                Token::LParen | Token::LBracket | Token::Function(_) => depth += 1,
                Token::RParen | Token::RBracket => depth = (depth - 1).max(0),
                _ => {}
            }
            i += 1;
        }
        false
    }

    /// 消耗样式声明块（支持 CSS 嵌套）。
    ///
    /// 返回 `(直接声明, 嵌套样式规则树, 嵌套 @规则)`。kill-switch 关闭时退化为纯声明（等价
    /// `consume_declaration_block`，嵌套规则丢弃），保证零回归回退。不消耗闭合 `}`
    ///（由 `parse_style_rule_structure` 消耗）。
    fn consume_style_block_with_nesting(&mut self) -> (Vec<Declaration>, Vec<ParsedStyleRule>, Vec<ParsedAtRule>) {
        if !Self::nesting_enabled() {
            return (self.consume_declaration_block(), vec![], vec![]);
        }
        let mut declarations = Vec::new();
        let mut nested: Vec<ParsedStyleRule> = Vec::new();
        let mut nested_at: Vec<ParsedAtRule> = Vec::new();

        loop {
            self.skip_whitespace();
            if matches!(self.peek(), Token::RBrace | Token::Eof) {
                break;
            }
            if matches!(self.peek(), Token::Semicolon) {
                self.advance();
                continue;
            }

            if matches!(self.peek(), Token::AtKeyword(_)) {
                // 嵌套 @规则：consume_nested_at_rule 消费全部 extent（prelude + `{...}`）。
                let pos_before = self.pos();
                match self.consume_nested_at_rule() {
                    Some(at) => nested_at.push(at),
                    None => {
                        if self.pos() == pos_before {
                            self.skip_malformed_qualified_rule();
                        }
                    }
                }
                continue;
            }

            if self.peek_starts_nested_rule() {
                let pos_before = self.pos();
                match self.parse_style_rule_structure(true) {
                    Some(r) => nested.push(r),
                    None => {
                        // 选择器非法：畸形 qualified rule 恢复（消耗到 `;`/`{...}`/`}`）。
                        if self.pos() == pos_before {
                            self.skip_malformed_qualified_rule();
                        }
                    }
                }
                continue;
            }

            if let Some(decl) = self.consume_declaration() {
                declarations.push(decl);
                if matches!(self.peek(), Token::Semicolon) {
                    self.advance();
                }
            } else {
                self.skip_malformed_declaration();
            }
        }

        (declarations, nested, nested_at)
    }

    /// 消耗嵌套 @规则（CSS 嵌套）：`@name prelude { body }` 或 `@name prelude;`。
    ///
    /// 全消费其 extent：prelude 跟踪 `()`/`[]`/Function 嵌套（块内 `;`/`}` 不终止），块体
    /// 以原始 token 序列保留（`{` 与匹配 `}` 之间的 token，不含两端括号）。条件式 @规则
    ///（@supports）解析条件就地存储；@media/@layer/通用按名 + prelude 字符串 + body 存储。
    fn consume_nested_at_rule(&mut self) -> Option<ParsedAtRule> {
        let name = match self.peek().clone() {
            Token::AtKeyword(n) => {
                self.advance();
                n
            }
            _ => return None,
        };

        let mut prelude = String::new();
        let mut group_depth: i32 = 0;
        loop {
            match self.peek() {
                Token::Eof => return None,
                Token::Semicolon | Token::RBrace if group_depth == 0 => {
                    if matches!(self.peek(), Token::Semicolon) {
                        self.advance();
                    }
                    // k113（css-mixins-1 §apply-rule）：嵌套 @apply 语句形捕获
                    //（registry 命中时编译期展开；未命中路径输出与 Statement 逐字节同）。
                    if name.eq_ignore_ascii_case("apply") {
                        return Some(ParsedAtRule::Apply {
                            name,
                            prelude: prelude.trim().to_string(),
                            contents: None,
                        });
                    }
                    return Some(ParsedAtRule::Statement {
                        name,
                        prelude: prelude.trim().to_string(),
                    });
                }
                Token::LBrace if group_depth == 0 => {
                    self.advance(); // {
                    let body_start = self.pos;
                    // 块体消耗只按 `{}` 计深（CSS Syntax L3 consume-a-simple-block：块以
                    // 匹配 `}` 结束）。不可用 `skip_simple_block`：其开启符在调用内消耗
                    //（深度从 1 起算），而此处 `{` 已消耗、深度从 0 起算——内容含嵌套
                    // `{...}` 时首个内部 `}` 归零提前返回，at-rule 自身闭 `}` 泄漏到外层
                    // 流（旧行为被顶层恢复静默丢弃掩盖；R5400 规范恢复把游离 `}` 当前奏
                    // 吞掉后即级联吞掉后随规则，driving: css-nesting/supports-rule）。
                    let mut depth: i32 = 1;
                    while depth > 0 {
                        match self.peek() {
                            Token::Eof => break,
                            Token::LBrace => depth += 1,
                            Token::RBrace => depth -= 1,
                            _ => {}
                        }
                        self.advance();
                    }
                    // body = `{` 与匹配 `}` 之间（不含两端）；正确闭合时 pos 已越过匹配
                    // `}`（排除），未闭合（EOF）时 pos 即 body 尽头。
                    let body_end = if depth == 0 { self.pos - 1 } else { self.pos };
                    let body: Vec<Token> = if body_start <= body_end {
                        self.tokens[body_start..body_end].to_vec()
                    } else {
                        vec![]
                    };
                    // k113：嵌套 @mixin 收集（仅双程 pass 1 有实效；块形输出不变——
                    // 落 GenericBlock 与今日逐字节同）。
                    if name.eq_ignore_ascii_case("mixin") {
                        let prelude_trimmed = prelude.trim().to_string();
                        self.collect_mixin_nested(&prelude_trimmed, &body);
                    }
                    return Some(Self::build_parsed_at_rule(&name, prelude.trim(), body));
                }
                Token::Function(_) | Token::LParen | Token::LBracket => {
                    group_depth += 1;
                    let _ = write!(prelude, "{}", self.peek());
                    self.advance();
                }
                Token::RParen | Token::RBracket => {
                    group_depth = (group_depth - 1).max(0);
                    let _ = write!(prelude, "{}", self.peek());
                    self.advance();
                }
                Token::Whitespace => {
                    prelude.push(' ');
                    self.advance();
                }
                _ => {
                    let _ = write!(prelude, "{}", self.peek());
                    self.advance();
                }
            }
        }
    }

    /// 按名称把 (name, prelude, body tokens) 装配为对应 `ParsedAtRule` 变体。
    fn build_parsed_at_rule(name: &str, prelude: &str, body: Vec<Token>) -> ParsedAtRule {
        // k113（css-mixins-1 §apply-rule）：嵌套 @apply 块形 `@apply --m { contents }`
        // 捕获——registry 命中时编译期展开，contents = apply 块（空块也压制
        // @contents 回退）；未命中路径输出与旧 GenericBlock 逐字节同。
        if name.eq_ignore_ascii_case("apply") {
            return ParsedAtRule::Apply {
                name: name.to_string(),
                prelude: prelude.to_string(),
                contents: Some(body),
            };
        }
        // R4582：嵌套 @container（`.a { @container --n not style(--p: v) { ... } }`）——
        // prelude 在子 Parser 上复用 parse_container_prelude 重解析为 ContainerRule，
        // body 相对父选择器编译（裸声明 → 合成 `&` 规则 = 外层选择器，css-nesting 语义）。
        // 旧实现落 GenericBlock 被求值端忽略（仅 name=media 处理）→ 嵌套 @container 整条
        // 无效（driving: style-negation-with-container-name @container 嵌套于 .test 内）。
        if name.eq_ignore_ascii_case("container") {
            let mut toks: Vec<Token> = Tokenizer::new(prelude).map(|s| s.token).collect();
            toks.push(Token::Eof);
            let mut sub = Parser::new(&mut toks);
            if let Some((cname, condition, extra_conditions)) = sub.parse_container_prelude() {
                return ParsedAtRule::Container(
                    ContainerRule {
                        name: cname,
                        condition,
                        extra_conditions,
                        rules: Vec::new(),
                    },
                    body,
                );
            }
            // prelude 解析失败：维持旧形态（GenericBlock 被忽略 = 整条规则不应用）。
        }
        if name.eq_ignore_ascii_case("supports") {
            if let Some(cond) = crate::supports_condition::parse_supports_condition(prelude) {
                return ParsedAtRule::Supports { condition: cond, body };
            }
        } else if name.eq_ignore_ascii_case("layer") {
            return ParsedAtRule::Layer {
                name: prelude.to_string(),
                body,
            };
        }
        // @media（下游评估 media query）/ @container / 通用 / @supports 条件解析失败 →
        // GenericBlock（下游仅处理 name=media，其余被忽略 = 无回归）。
        ParsedAtRule::GenericBlock {
            name: name.to_ascii_lowercase(),
            prelude: prelude.to_string(),
            body,
        }
    }

    /// 自顶向下编译 `ParsedStyleRule` 树为扁平 `Vec<Rule>`，线程父级选择器。
    ///
    /// - 自身选择器经 `desugar_selectors` 相对 `parent` 去糖（顶层无 `&` → 原样；
    ///   顶层含 `&` → `:scope`；嵌套含 `&` → 替换父级；嵌套无 `&` → 隐式后代前缀）。
    /// - 去糖后的自身选择器成为子规则的父级（递归）。
    /// - **unsupported 守卫**：`&` 出现在 `:has()` 参数内（相对选择器 + `&`，如 `:has(> &)`）
    ///   的嵌套规则被跳过——该组合的相对选择器去糖需专门处理（R2260 defer），跳过 = 丢弃 =
    ///   R2260 前行为，零回归。
    ///
    /// `mx`：k113 `@mixin` 上下文（嵌套 `@apply` 展开站——见 [`mixins`]）。
    fn compile_parsed_style_rule(rule: ParsedStyleRule, parent: Option<&[Selector]>, mx: Mx) -> Vec<Rule> {
        let own = desugar_selectors(&rule.selectors, parent);
        let mut out = Vec::new();
        if !own.is_empty() {
            // k117（css-mixins-1 §cssom）：块内 `@apply` 语句保留原文条目进声明列表
            //（CSSOM cssText 读回门——mixin-cssom 'serialization of rule with
            // @apply' `#foo { @apply --m1; }` 形）。展开/求值语义不变（展开规则
            // 照旧产出；条目由求值端按属性名跳过、序列化端按 k117 臂回放原文）。
            // 条目一律追加声明尾（语料形 @apply 皆居尾序；一般交错序 FIXME(k117+)
            // 待 AST 交错序重构）。
            let mut declarations = rule.declarations;
            for at in &rule.nested_at {
                if let ParsedAtRule::Apply { prelude, contents, .. } = at {
                    declarations.push(Self::apply_declaration_entry(prelude, contents.as_deref()));
                }
            }
            out.push(Rule::Style(StyleRule {
                selectors: own.clone(),
                declarations,
                apply_expanded: false,
            }));
        }
        for child in rule.nested {
            if selectors_have_amp_inside_has(&child.selectors) {
                continue; // unsupported 相对选择器 + & 嵌套：跳过（零回归）
            }
            out.extend(Self::compile_parsed_style_rule(child, Some(&own), mx));
        }
        for at in rule.nested_at {
            // 嵌套 @规则 body 相对父级 own 重父化：body 在子 Parser 上重解析为声明+嵌套树，
            // 合成 `&` 规则包裹后相对 own 编译（裸声明 → 隐式 & → own；嵌套规则 → 相对 own），
            // 再包裹回对应 @规则变体。k113：`@apply` 变体先走展开站。
            out.extend(Self::compile_nested_at_rules(at, Some(&own), mx));
        }
        out
    }

    /// k117：`@apply` 原文条目（声明载体）——property 固定 `"@apply"`；语句形
    /// value = prelude（`--m1`），块形 value = `{prelude} { decls }` canonical
    ///（`--m2 { color: green; }`——body 声明经子 parse 重序列化，空体 `{ }`）。
    /// 求值端按属性名跳过；序列化端（wire/shim）按 k117 臂回放。
    fn apply_declaration_entry(prelude: &str, contents: Option<&[Token]>) -> Declaration {
        match contents {
            None => Declaration {
                property: "@apply".to_string(),
                value: prelude.trim().to_string(),
                important: false,
            },
            Some(body) => {
                let decls = if body.is_empty() {
                    String::new()
                } else {
                    let mut toks = body.to_vec();
                    toks.push(Token::Eof);
                    let mut sub = Parser::new(&mut toks);
                    let (declarations, _, _) = sub.consume_style_block_with_nesting();
                    declarations
                        .iter()
                        .map(|d| {
                            if d.important {
                                format!("{}: {} !important;", d.property, d.value)
                            } else {
                                format!("{}: {};", d.property, d.value)
                            }
                        })
                        .collect::<Vec<_>>()
                        .join(" ")
                };
                Declaration {
                    property: "@apply".to_string(),
                    // 空体 canonical `{ }`（mixin-cssom 'empty contents block' 形——
                    // `{  }` 双空格错形）。
                    value: if decls.is_empty() {
                        format!("{} {{ }}", prelude.trim())
                    } else {
                        format!("{} {{ {} }}", prelude.trim(), decls)
                    },
                    important: false,
                }
            }
        }
    }

    /// k113：嵌套 @规则编译入口——`@apply` 变体先走展开站（registry 命中 → 展开为
    /// 规则列表）；未命中/跳过回落单规则路径（与旧输出逐字节同）。语句形 `@apply`
    /// 顶层（样式表根 / @规则块体直缀）不经此站——`consume_one_rule` generic 臂
    /// 原样（apply-top-level：顶层 @apply 无效红线）。
    fn compile_nested_at_rules(at: ParsedAtRule, parent: Option<&[Selector]>, mx: Mx) -> Vec<Rule> {
        if let ParsedAtRule::Apply {
            ref prelude,
            ref contents,
            ..
        } = at
        {
            if let Some((registry, frames)) = mx {
                if let Some(mut rules) =
                    expand_apply(registry, frames, prelude, contents.as_deref(), parent.unwrap_or(&[]))
                {
                    // k117：展开产物全量置标记（含嵌套子规则）——求值域保留，
                    // CSSOM 枚举面（wire/shim cssRules 读）跳过。
                    for r in &mut rules {
                        if let Rule::Style(sr) = r {
                            sr.apply_expanded = true;
                        }
                    }
                    return rules;
                }
            }
        }
        Self::compile_nested_at_rule(at, parent, mx).into_iter().collect()
    }

    /// 编译嵌套 @规则：body tokens 重解析 + 合成 `&` 包裹 + 相对父级编译 + 包裹回 @变体。
    /// `mx`：k113 `@mixin` 上下文（体经 `compile_at_body` 子解析后，嵌套 `@apply`
    /// 按当前帧链继续展开——mixin 体级嵌套调用/调用环）。
    fn compile_nested_at_rule(at: ParsedAtRule, parent: Option<&[Selector]>, mx: Mx) -> Option<Rule> {
        match at {
            ParsedAtRule::Statement { name, prelude } => Some(Rule::At(AtRule {
                name,
                prelude,
                body: AtRuleBody::Statement,
            })),
            ParsedAtRule::Apply {
                name,
                prelude,
                contents,
            } => {
                // 未命中/跳过回落：与旧 Statement / GenericBlock 输出逐字节同
                //（块形 name 走 GenericBlock 的 ASCII 小写；语句形保原词形）。
                match contents {
                    Some(body) => Some(Rule::At(AtRule {
                        name: name.to_ascii_lowercase(),
                        prelude,
                        body: AtRuleBody::Block(Self::compile_at_body(body, parent, mx)),
                    })),
                    None => Some(Rule::At(AtRule {
                        name,
                        prelude,
                        body: AtRuleBody::Statement,
                    })),
                }
            }
            ParsedAtRule::GenericBlock { name, prelude, body } => {
                let rules = Self::compile_at_body(body, parent, mx);
                Some(Rule::At(AtRule {
                    name,
                    prelude,
                    body: AtRuleBody::Block(rules),
                }))
            }
            ParsedAtRule::Supports { condition, body } => {
                let rules = Self::compile_at_body(body, parent, mx);
                Some(Rule::Supports(SupportsRule { condition, rules }))
            }
            ParsedAtRule::Layer { name, body } => {
                let rules = Self::compile_at_body(body, parent, mx);
                Some(Rule::Layer(LayerRule { name, rules }))
            }
            // R4582：嵌套 @container——body 相对父选择器编译（裸声明 → 合成 `&` 规则
            // = 外层选择器），与顶层 Rule::Container 求值端共用（matcher 按
            // evaluate_container_condition 评估后 collect_from_rules 全量匹配）。
            ParsedAtRule::Container(mut cr, body) => {
                cr.rules = Self::compile_at_body(body, parent, mx);
                Some(Rule::Container(cr))
            }
        }
    }

    /// 在子 Parser 上重解析 @规则 body tokens 为声明+嵌套树，合成 `&` 规则相对 `parent`
    /// 编译，返回扁平 body 规则列表。body 内裸声明经合成 `&` → `parent`（隐式 `& { ... }`），
    /// body 内嵌套规则相对 `parent` 去糖——与父样式规则 body 语义一致。
    /// `mx`：k113 展开上下文穿透（k113 展开调用携子帧链——嵌套 `@apply` 继续展开）。
    fn compile_at_body(body_tokens: Vec<Token>, parent: Option<&[Selector]>, mx: Mx) -> Vec<Rule> {
        if body_tokens.is_empty() {
            return vec![];
        }
        let mut toks = body_tokens;
        toks.push(Token::Eof);
        let mut sub = Parser::new(&mut toks);
        let (declarations, nested, nested_at) = sub.consume_style_block_with_nesting();
        let synth = ParsedStyleRule {
            selectors: vec![amp_selector()],
            declarations,
            nested,
            nested_at,
        };
        Self::compile_parsed_style_rule(synth, parent, mx)
    }

    /// 消耗选择器列表。
    ///
    /// `nesting=true` 时（CSS 嵌套上下文：规则位于父样式规则的声明块内），前导组合器
    /// （`> .c` / `+ .c` / `~ .c`）注入嵌套选择器 `&` 作为隐式主题（→ `& > .c`），
    /// 而非通用选择器 `*`。`&` 本身始终由 `consume_compound_selector` 解析为
    /// `SubclassSelector::Nesting`（与 nesting 标志无关）。
    fn consume_selector_list(&mut self, nesting: bool) -> Option<Vec<Selector>> {
        let mut selectors = Vec::new();

        loop {
            self.skip_whitespace();

            if matches!(self.peek(), Token::LBrace | Token::Eof) {
                break;
            }

            // CSS Selectors L3：选择器列表中任一非法选择器（如未知伪类）invalidates 整个列表
            // → 整条规则丢弃（driving: selectors-parsing-001 `p:invalidPseudoClass, p.test1`）。
            // 旧实现跳过 None 选择器继续，导致同组其他合法选择器（如 p.test1）泄漏应用。
            let sel = self.consume_selector(nesting)?;
            selectors.push(sel);

            self.skip_whitespace();

            if matches!(self.peek(), Token::Comma) {
                self.advance();
                continue;
            }

            break;
        }

        if selectors.is_empty() { None } else { Some(selectors) }
    }

    /// 消耗单个复杂选择器。
    ///
    /// `nesting=true` 时前导组合器注入 `&`（嵌套选择器）而非 `*`（通用选择器）——
    /// 见 `consume_selector_list` 文档。
    fn consume_selector(&mut self, nesting: bool) -> Option<Selector> {
        let mut parts = Vec::new();

        loop {
            self.skip_whitespace();

            // 检查是否到达选择器列表的结束位置
            if matches!(self.peek(), Token::LBrace | Token::Comma | Token::RBrace | Token::Eof) {
                break;
            }

            // 处理前导组合器（如 :has(> .child) / 嵌套 `> .c`），隐式添加主题化合物：
            // 嵌套上下文 → `&`（SubclassSelector::Nesting），否则 → `*`（Universal）。
            let leading_combinator = match self.peek() {
                Token::Delim('>') => {
                    self.advance();
                    self.skip_whitespace();
                    Some(Combinator::Child)
                }
                Token::Delim('+') => {
                    self.advance();
                    self.skip_whitespace();
                    Some(Combinator::NextSibling)
                }
                Token::Delim('~') => {
                    self.advance();
                    self.skip_whitespace();
                    Some(Combinator::SubsequentSibling)
                }
                _ => None,
            };

            if leading_combinator.is_some() {
                // 隐式主题：嵌套上下文用 `&`（SubclassSelector::Nesting），否则通用选择器 `*`。
                // `&` 经 compile 算法替换为父级化合物；`:has(> .c)` 等函数参数仍用 `*`。
                let implicit = if nesting {
                    CompoundSelector {
                        type_selector: None,
                        subclass_selectors: vec![SubclassSelector::Nesting],
                    }
                } else {
                    CompoundSelector {
                        type_selector: Some(TypeSelector::Universal),
                        subclass_selectors: vec![],
                    }
                };
                parts.push((implicit, leading_combinator));
                continue;
            }

            let compound = self.consume_compound_selector()?;

            // 保存当前位置，检查 skip_whitespace 是否跳过了空白
            let pos_before_ws = self.pos;
            self.skip_whitespace();
            let had_whitespace = self.pos > pos_before_ws;

            // 检查组合器
            let combinator = match self.peek() {
                // 使用 Delim 处理组合器
                Token::Delim('>') => {
                    self.advance();
                    self.skip_whitespace();
                    Some(Combinator::Child)
                }
                Token::Delim('+') => {
                    self.advance();
                    self.skip_whitespace();
                    Some(Combinator::NextSibling)
                }
                Token::Delim('~') => {
                    self.advance();
                    self.skip_whitespace();
                    Some(Combinator::SubsequentSibling)
                }
                Token::LBrace | Token::Comma | Token::RBrace | Token::Eof => None,
                _ => {
                    // 后代组合器（空白分隔）
                    if had_whitespace {
                        Some(Combinator::Descendant)
                    } else {
                        None
                    }
                }
            };

            parts.push((compound, combinator));

            if combinator.is_none() {
                break;
            }

            // 检查是否继续
            self.skip_whitespace();
            if matches!(self.peek(), Token::LBrace | Token::Comma | Token::RBrace | Token::Eof) {
                break;
            }
        }

        if parts.is_empty() {
            None
        } else {
            // `::slotted` 仅允许出现在选择器最后一个化合物（CSS Shadow §3.2.4：
            // ::slotted 之后缀组合器非法——slotted-parsing `::slotted(*) span` driving）。
            if parts.len() > 1
                && parts[..parts.len() - 1].iter().any(|(c, _)| {
                    c.subclass_selectors
                        .iter()
                        .any(|s| matches!(s, SubclassSelector::PseudoElement(PseudoElementSelector::Slotted(_))))
                })
            {
                return None;
            }
            Some(Selector {
                complex: ComplexSelector { parts },
            })
        }
    }

    /// 已知**简单**伪类名（非函数形式）。CSS Selectors L4 + 常见浏览器伪类。
    /// vendor 前缀（`-` 开头，如 `-webkit-`/`-moz-`）视为已知（容忍）。
    /// 未知伪类使选择器非法（CSS Selectors L3 §13：未知伪类 invalidates 选择器 → 整个选择器
    /// 列表非法 → 规则丢弃）。driving: selectors-parsing-001 `p:invalidPseudoClass, p.test1 {...}`
    /// —— `:invalidPseudoClass` 未知故整条规则（含 `p.test1`）应丢弃，`p.test1` 不应用。
    fn is_known_simple_pseudo_class(name: &str) -> bool {
        if name.starts_with('-') {
            return true; // vendor 前缀容忍
        }
        matches!(
            name,
            "link"
                | "visited"
                | "hover"
                | "active"
                | "focus"
                | "focus-visible"
                | "focus-within"
                | "any-link"
                | "local-link"
                | "target"
                | "target-within"
                | "scope"
                | "root"
                | "empty"
                | "blank"
                | "first-child"
                | "last-child"
                | "only-child"
                | "first-of-type"
                | "last-of-type"
                | "only-of-type"
                | "enabled"
                | "disabled"
                | "checked"
                | "indeterminate"
                | "default"
                | "required"
                | "optional"
                | "valid"
                | "invalid"
                | "in-range"
                | "out-of-range"
                | "placeholder-shown"
                | "read-only"
                | "read-write"
                | "user-invalid"
                | "defined"
                | "fullscreen"
                | "modal"
                | "picture-in-picture"
                | "playing"
                | "paused"
                | "muted"
                | "seeking"
                | "buffering"
                | "stalled"
                | "volume-locked"
                | "autoplay"
                | "locked"
                | "current"
                | "past"
                | "future"
                | "spatial-navigation"
                | "inert"
                | "has-slotted"
                // `:filtered`——filterable select 过滤态（whatwg/html #12050 谱系，
                // open-ui combobox explainer）；matcher 臂经 Document 注入权威判定。
                | "filtered"
                | "open"
                | "closed"
                | "top-layer"
        )
    }

    /// 已知函数伪类名（`name(...)` 形式，未被上方 match 显式分发处理的）。
    /// `:host(...)`/`:host-context(...)` 已显式分发（CSS Scoping §3/§4），不在宽容清单。
    fn is_known_function_pseudo_class(name: &str) -> bool {
        if name.starts_with('-') {
            return true;
        }
        matches!(name, "dir" | "matches" | "any" | "nth-col" | "nth-last-col")
    }

    /// 已知伪元素名。vendor 前缀视为已知；view-transition-* 函数形仅限
    /// 四个函数名（裸形/未知 view-transition-* 非法），见函数伪元素名单。
    fn is_known_pseudo_element(name: &str) -> bool {
        if name.starts_with('-') {
            return true;
        }
        matches!(
            name,
            "first-line"
                | "first-letter"
                | "before"
                | "after"
                | "selection"
                | "placeholder"
                | "backdrop"
                | "marker"
                | "cue"
                | "grammar-error"
                | "spelling-error"
                | "file-selector-button"
                | "details-content"
                // R5359（css-select-6 §picker）：`::picker-icon` 裸形式放行（无参伪元素；
                // 支持性由 style-system supports 名单按 chrome 探针矩阵裁决）。
                | "picker-icon"
                | "search-text"
                | "target-text"
                | "view-transition"
                | "highlight"
                | "shadow-tree"
                | "content"
                // R4257（CSS Overflow 5）：scroll-marker 组盒/标记/滚动按钮伪元素——
                // `::scroll-marker-group` 由 style-system 计算伪样式 + layout 生成组盒 +
                // paint 伪样式绘制（切片 1 组盒）；`::scroll-marker`/`::scroll-button`
                // 先放行选择器解析（布局/绘制支持后续切片）。
                | "scroll-marker-group"
                | "scroll-marker"
                | "scroll-button"
        )
    }

    /// R4262（CSS Overflow 5 §scroll-buttons）：带参伪元素白名单——`::scroll-button(<arg>)`。
    /// R5359（css-select-6 §picker）：`::picker(<select>)` 加入（裸 `::picker` 仍不在此
    /// 列 = 非法，JS 判据 CSS-supports-selector-picker：chrome 对 selector(select::picker)
    /// 报 false）。
    fn is_known_functional_pseudo_element(name: &str) -> bool {
        matches!(
            name,
            "scroll-button"
                | "picker"
                | "highlight"
                | "view-transition-group"
                | "view-transition-image-pair"
                | "view-transition-old"
                | "view-transition-new"
        )
    }

    /// k564 css-view-transitions-1/2：`::view-transition-*( <pt-name-selector>)` 参数
    /// 解析——`*` 或 `<custom-ident>`（排除 CSS-wide/default），后跟零或多个 `.class`。
    /// Token 流按 base + (`.` Ident)* + `)` 严格收口（空白/逗号/组合器/空参/`*.*` 拒）。
    fn consume_view_transition_pseudo_element(&mut self, name: String) -> Option<PseudoElementSelector> {
        let mut arg = String::new();
        match self.peek().clone() {
            Token::Delim('*') => {
                self.advance();
                arg.push('*');
            }
            Token::Ident(s) => {
                let low = s.to_ascii_lowercase();
                if matches!(
                    low.as_str(),
                    "initial" | "inherit" | "unset" | "revert" | "revert-layer" | "revert-rule" | "default"
                ) {
                    return None;
                }
                arg.push_str(&s);
                self.advance();
            }
            _ => return None,
        }
        loop {
            match self.peek().clone() {
                Token::Delim('.') => {
                    self.advance();
                    let Token::Ident(cls) = self.peek().clone() else {
                        return None;
                    };
                    if cls.is_empty() {
                        return None;
                    }
                    self.advance();
                    arg.push('.');
                    arg.push_str(&cls);
                }
                Token::RParen => {
                    self.advance();
                    return Some(PseudoElementSelector::Functional { name, arg });
                }
                _ => return None,
            }
        }
    }

    /// R5359：带参伪元素参数合法性按名分派——scroll-button 方向关键字族（R4262）/
    /// picker 仅接受 `select`（css-select-6：现行规范仅 select 提供可拾取控件，
    /// chromium 同；FIXME: 规范扩展其他宿主元素时同步放宽）。
    fn is_valid_functional_pseudo_element_arg(name: &str, arg: &str) -> bool {
        match name {
            "scroll-button" => Self::is_valid_scroll_button_arg(arg),
            "picker" => arg == "select",
            // k136（css-pseudo-4 §highlight-selectors）：`::highlight(<ident-name>)`——
            // 高亮名 = `<ident>` 非通配（`*` 是 view-transition 专属形；Ident 臂解码
            // 后非空恒真，`*` 走 Delim 臂须显式拒）。裸 `::highlight`（无参）不入
            // 本臂（Standard 名单不含 highlight，仍非法）。样式表解析此前整体弃
            // 规则（is_known 名单缺位）＝`::highlight(x)` 规则全丢（伪样式存储/
            // gCS 投影读无源）；dom/query.rs 选择器合法性走 k132 既有表，不受本臂。
            "highlight" => arg != "*",
            _ => false,
        }
    }

    /// R4262：`::scroll-button(<arg>)` 方向关键字合法性（CSS Overflow 5：非法参数 =
    /// 选择器非法）。flow/logical/physical 别名归一化放行；`*` 通配全部方向。
    fn is_valid_scroll_button_arg(arg: &str) -> bool {
        matches!(
            arg,
            "*" | "block-start"
                | "block-end"
                | "inline-start"
                | "inline-end"
                | "box-start"
                | "box-end"
                | "self-start"
                | "self-end"
                | "start"
                | "end"
                | "up"
                | "down"
                | "left"
                | "right"
                | "top"
                | "bottom"
        )
    }

    /// tree-abiding 伪元素名表（CSS Shadow §3.2.4：`::slotted` 缀后仅 tree-abiding
    /// 伪元素可缀；css-pseudo-4 §3 tree-abiding 定义 + css-overflow-5 scroll 家族）。
    /// `::slotted` 自身不在表内——不得二次缀连。输入为已归一化小写名。
    fn is_tree_abiding_pseudo_element(name: &str) -> bool {
        matches!(
            name,
            "before"
                | "after"
                | "marker"
                | "placeholder"
                | "file-selector-button"
                | "details-content"
                | "picker-icon"
                | "scroll-marker"
                | "scroll-marker-group"
                | "scroll-button"
        )
    }

    /// 解析 `::slotted(<compound-selector>)` 的 Ident+`(` 形态（调用时伪元素名已消耗、
    /// peek 为 `(`）。见 [`Self::consume_slotted_argument`]。
    fn consume_slotted_pseudo_element(&mut self) -> Option<SubclassSelector> {
        self.advance(); // (
        let arg = self.consume_slotted_argument()?;
        if !matches!(self.peek(), Token::RParen) {
            return None;
        }
        self.advance(); // )
        Some(SubclassSelector::PseudoElement(PseudoElementSelector::Slotted(arg)))
    }

    /// 解析 `::slotted` 参数 `<compound-selector>`（CSS Shadow §3.2.4：语法为单化合物
    /// 选择器，组合器链非法）。空参数（`::slotted()`）非法——consume_compound_selector
    /// 对空化合物返 None。`:has` 入参合法（csswg-drafts#10586 后形态；
    /// slotted-has-001..004 driving：`::slotted(:has(:first-child))` 须命中）。
    /// FIXME(45-M2+)：宽容解析形态（`::slotted(:invalid)` 整体不塌）未实现——参数
    /// 非法即整选择器非法（更严；slotted-parsing 的 forgiving 臂归 testharness 面）。
    fn consume_slotted_argument(&mut self) -> Option<Box<CompoundSelector>> {
        self.skip_whitespace();
        let arg = self.consume_compound_selector()?;
        Some(Box::new(arg))
    }

    /// 消耗 `::part(<ident-list>)` 实参（CSS Shadow Parts §3.2.2，
    /// https://drafts.csswg.org/css-shadow-parts/#part）：空白分隔的非空 ident
    /// 列表，直到 `)`。每个 ident 前跳空白（`::part( a  b )` 合法）；名单空
    /// 或含非法 token（ident 外）→ None（选择器非法，调用方丢整条规则）。
    /// ident 归一化小写（匹配面与 `part` 属性 token 小写比对一致）。
    fn consume_part_ident_list(&mut self) -> Option<Vec<String>> {
        let mut names = Vec::new();
        loop {
            self.skip_whitespace();
            match self.peek().clone() {
                Token::Ident(id) => {
                    self.advance();
                    names.push(id.to_ascii_lowercase());
                }
                Token::RParen => break,
                _ => return None,
            }
        }
        if names.is_empty() { None } else { Some(names) }
    }

    /// 消耗复合选择器。
    fn consume_compound_selector(&mut self) -> Option<CompoundSelector> {
        let mut type_selector = None;
        let mut subclass_selectors = Vec::new();
        // `::slotted` 缀后限制状态位（45 号 M2）：Slotted 子类入列后，compound 内
        // 只允许再缀 tree-abiding 伪元素（见循环内各门）。
        let mut slotted_seen = false;
        // `::part` 缀后限制状态位（k133，CSS Shadow Parts §3.2.2）：Part 子类入列后，
        // compound 内禁止再缀 `#id`/`.class`/[attr]/`&` 成分与二次 `::part`/`::slotted`
        //；伪类缀后语法合法（行为面由匹配语义裁决：checked/disabled 常规匹配、
        // :hover 等交互态无模拟不生效）；后缀伪元素经既有 is_known_pseudo_element
        // 白名单（已涵盖 ::part 合法缀后面，与 dom/query.rs k132 缀后表对齐）。
        let mut part_seen = false;

        // 类型选择器（R3757：支持 CSS Namespaces 3 §3.1 的 `prefix|name` / `*|name` /
        // `prefix|*` 形式——`|` 为 Delim，前置 Ident/`*` 与后置 Ident/`*` 组合解析；
        // 未注册前缀 → 整条选择器非法（返回 None，调用方丢整条规则）。
        // 裸 tag：若样式表声明了 default namespace 且不在 :is() 等函数参数上下文
        //（Selectors 4 §4.2：函数参数内 default ns 不作用于主题化合物），解析为
        // Namespaced{ns:Some(default)} 使匹配按元素命名空间相等比较。
        let default_ns = self.namespace_prefixes.get("").cloned();
        match self.peek().clone() {
            Token::Ident(tag) => {
                self.advance();
                if matches!(self.peek(), Token::Delim('|')) {
                    self.advance();
                    type_selector = Some(self.consume_namespaced_name(Some(tag))?);
                } else if let Some(url) = default_ns {
                    type_selector = Some(TypeSelector::Namespaced {
                        ns: Some(url),
                        name: tag,
                    });
                } else {
                    type_selector = Some(TypeSelector::Tag(tag));
                }
            }
            Token::Delim('*') => {
                self.advance();
                if matches!(self.peek(), Token::Delim('|')) {
                    self.advance();
                    type_selector = Some(self.consume_namespaced_name(None)?);
                } else {
                    type_selector = Some(TypeSelector::Universal);
                }
            }
            _ => {}
        }

        // 子类选择器循环
        loop {
            // `::slotted` 缀后粗门（slotted-parsing 契约）：Slotted 之后任何子类选择器
            // 起始形态（`#id`/`.class`/[attr]/`&`）整选择器非法（CSS Shadow §3.2.4：缀后仅
            // tree-abiding 伪元素——`::slotted(*).class` 等逐案 driving）。终止符
            //（Whitespace/LBrace/Comma/RParen/Eof）不在列——compound 边界照常 break。
            // `::part` 同契约（CSS Shadow Parts §3.2.2：`::part()` 后不可缀其他 compound
            // 成分——`::part(x).foo` 非法）。
            if (slotted_seen || part_seen)
                && matches!(
                    self.peek(),
                    Token::Hash(_) | Token::Delim('.') | Token::LBracket | Token::Delim('&')
                )
            {
                return None;
            }
            match self.peek().clone() {
                // ID 选择器
                Token::Hash(id) => {
                    subclass_selectors.push(SubclassSelector::Id(id));
                    self.advance();
                }
                // 类选择器
                Token::Delim('.') => {
                    self.advance();
                    if let Token::Ident(cls) = self.peek().clone() {
                        subclass_selectors.push(SubclassSelector::Class(cls));
                        self.advance();
                    }
                }
                // 属性选择器
                Token::LBracket => {
                    self.advance();
                    if let Some(attr_sel) = self.consume_attribute_selector() {
                        subclass_selectors.push(SubclassSelector::Attribute(attr_sel));
                    }
                }
                // 伪类 / 伪元素选择器
                Token::Colon => {
                    self.advance();
                    if matches!(self.peek(), Token::Colon) {
                        // 伪元素（::before, ::after）
                        self.advance();
                        if let Token::Ident(name) = self.peek().clone() {
                            // CSS 伪元素名 ASCII 大小写不敏感（CSS Syntax §5），归一化为小写
                            // 供下游 matcher 按小写名匹配（WPT case-sensitive-003 `::FiRst-LiNe`）。
                            let name = name.to_ascii_lowercase();
                            // 缀后门：Slotted 之后再缀非 tree-abiding 伪元素（含二次
                            // `::slotted`、`::first-line`/`::selection` 等 originating
                            // 形态）整选择器非法（CSS Shadow §3.2.4 + slotted-parsing）。
                            if slotted_seen && !Self::is_tree_abiding_pseudo_element(&name) {
                                return None;
                            }
                            // `::slotted(<compound-selector>)`（45 号 M2，CSS Shadow §3.2.4，
                            // https://drafts.csswg.org/css-shadow-1/#slotted-pseudo）：Ident+`(`
                            // 形态（伪元素名与 `(` 间有空白时）。无参裸 `::slotted` 非法
                            //（不在 is_known_pseudo_element 表，合法形态只经本臂产出）。
                            if name == "slotted" {
                                subclass_selectors.push(self.consume_slotted_pseudo_element()?);
                                slotted_seen = true;
                                continue;
                            }
                            // `::part(<ident-list>)`（k133，CSS Shadow Parts §3.2.2，
                            // https://drafts.csswg.org/css-shadow-parts/#part）：Ident+`(`
                            // 形态（名与 `(` 间可有空白）。裸 `::part` / 空名单非法；二次
                            // `::part`/`::slotted` 缀后由下方 part_seen 门拦截。
                            if name == "part" {
                                // 缀后门：Part 之后二次 `::part` 非法（门在臂首——
                                // 臂先于下方通用拦截位可达）。
                                if part_seen {
                                    return None;
                                }
                                self.advance(); // `part` ident
                                self.skip_whitespace();
                                if !matches!(self.peek(), Token::LParen) {
                                    return None; // 裸 `::part` 非法（css-shadow-parts §3.2.2）
                                }
                                self.advance(); // (
                                let names = self.consume_part_ident_list()?;
                                if !matches!(self.peek(), Token::RParen) {
                                    return None;
                                }
                                self.advance(); // )
                                subclass_selectors
                                    .push(SubclassSelector::PseudoElement(PseudoElementSelector::Part { names }));
                                part_seen = true;
                                continue;
                            }
                            // 缀后门：Part 之后 `::slotted` 形态非法（::part 臂内自拦
                            // 二次 part——此处只补 slotted；二者均在专用臂，白名单
                            // 检查不可达——显式拦）。
                            if part_seen && name == "slotted" {
                                return None;
                            }
                            // 未知伪元素使选择器非法（CSS Selectors L3），返回 None
                            if !Self::is_known_pseudo_element(&name) {
                                return None;
                            }
                            self.advance();
                            // R4262（CSS Overflow 5 §scroll-buttons）：函数伪元素
                            // `::scroll-button(<direction>)`——`::name(...)` 形式此前
                            // 悬空 LParen 使整条规则非法被弃（同 ::scroll-marker-group
                            // 切片 1 前困境）。仅放行已知函数伪元素，参数须为合法方向
                            // 关键字或 `*`（CSS：非法参数 = 选择器非法）。
                            if matches!(self.peek(), Token::LParen) {
                                if !Self::is_known_functional_pseudo_element(&name) {
                                    self.consume_balanced_function_args();
                                    return None;
                                }
                                self.advance(); // (
                                if name.starts_with("view-transition-") {
                                    let sel = self.consume_view_transition_pseudo_element(name)?;
                                    subclass_selectors.push(SubclassSelector::PseudoElement(sel));
                                    continue;
                                }
                                let arg = match self.peek().clone() {
                                    Token::Ident(a) => a.to_ascii_lowercase(),
                                    Token::Delim('*') => "*".to_string(),
                                    _ => return None,
                                };
                                if !Self::is_valid_functional_pseudo_element_arg(&name, &arg) {
                                    return None;
                                }
                                self.advance();
                                if !matches!(self.peek(), Token::RParen) {
                                    return None;
                                }
                                self.advance(); // )
                                subclass_selectors.push(SubclassSelector::PseudoElement(
                                    PseudoElementSelector::Functional { name, arg },
                                ));
                                continue;
                            }
                            subclass_selectors
                                .push(SubclassSelector::PseudoElement(PseudoElementSelector::Standard(name)));
                        } else if let Token::Function(name) = self.peek().clone() {
                            // R4262：函数伪元素 Function token 形式——tokenizer 对
                            // `ident + (` 无空白直连产生 Function（已含 `(`），如
                            // `::scroll-button(block-end)`。语义同 Ident+LParen 分支。
                            let name = name.to_ascii_lowercase();
                            // 缀后门：Slotted 之后 Function token 形式伪元素同受白名单
                            // 限制——二次 `::slotted`（不在 tree-abiding 表）等非法
                            //（CSS Shadow §3.2.4；同 Ident 分支口径）。
                            if slotted_seen && !Self::is_tree_abiding_pseudo_element(&name) {
                                return None;
                            }
                            // `::slotted(...)` Function token 形态（无空白直连，WPT 主用形态）。
                            if name == "slotted" {
                                self.advance(); // Function token（已含 `(`）
                                let arg = self.consume_slotted_argument()?;
                                if !matches!(self.peek(), Token::RParen) {
                                    return None;
                                }
                                self.advance(); // )
                                subclass_selectors
                                    .push(SubclassSelector::PseudoElement(PseudoElementSelector::Slotted(arg)));
                                slotted_seen = true;
                                continue;
                            }
                            // `::part(<ident-list>)` Function token 形态（k133，无空白
                            // 直连 WPT 主用形态，同 `::slotted(...)` 口径）。裸 `::part`
                            // 不产生 Function token（Ident 分支已拦）。
                            if name == "part" {
                                // 缀后门：Part 之后 Function 形态二次 `::part` 非法
                                //（门在臂首，同 Ident 臂口径）。
                                if part_seen {
                                    return None;
                                }
                                self.advance(); // Function token（已含 `(`）
                                let names = self.consume_part_ident_list()?;
                                if !matches!(self.peek(), Token::RParen) {
                                    return None;
                                }
                                self.advance(); // )
                                subclass_selectors
                                    .push(SubclassSelector::PseudoElement(PseudoElementSelector::Part { names }));
                                part_seen = true;
                                continue;
                            }
                            if !Self::is_known_functional_pseudo_element(&name) {
                                return None;
                            }
                            self.advance(); // Function token（已含 `(`）
                            if name.starts_with("view-transition-") {
                                let sel = self.consume_view_transition_pseudo_element(name)?;
                                subclass_selectors.push(SubclassSelector::PseudoElement(sel));
                                continue;
                            }
                            let arg = match self.peek().clone() {
                                Token::Ident(a) => a.to_ascii_lowercase(),
                                Token::Delim('*') => "*".to_string(),
                                _ => return None,
                            };
                            if !Self::is_valid_functional_pseudo_element_arg(&name, &arg) {
                                return None;
                            }
                            self.advance();
                            if !matches!(self.peek(), Token::RParen) {
                                return None;
                            }
                            self.advance(); // )
                            subclass_selectors.push(SubclassSelector::PseudoElement(
                                PseudoElementSelector::Functional { name, arg },
                            ));
                        }
                    } else if let Token::Ident(name) = self.peek().clone() {
                        // 简单伪类或函数伪类（Ident + LParen 形式）。伪类名 ASCII 大小写不敏感
                        // （CSS Syntax §5），归一化为小写——既为下方 `match name.as_str()` 分发，
                        // 也为 PseudoClassSelector::Simple 存储供 matcher 匹配（WPT case-sensitive-003）。
                        let name = name.to_ascii_lowercase();
                        // 缀后门：Slotted 之后单冒号仅 tree-abiding 伪元素别名
                        //（before/after）可用，其余伪类/伪元素非法（CSS Shadow §3.2.4；
                        // Function token 形式伪类由下方独立分支门拦截）。
                        // FIXME(45-M2+)：`:is()`/`:where()` 宽容解析形态（slotted-parsing
                        // test_valid_forgiving_selector 臂）未按宽容语义放行——整选择器
                        // 非法更严，reftest 语料无观测面（testharness 面，42 号）。
                        if slotted_seen && !Self::is_tree_abiding_pseudo_element(&name) {
                            return None;
                        }
                        self.advance();
                        if matches!(self.peek(), Token::LParen) {
                            self.advance(); // (
                            // 解析函数伪类参数
                            let pseudo = match name.as_str() {
                                "not" => self.parse_pseudo_class_function_list("not")?,
                                "is" => self.parse_pseudo_class_function_list("is")?,
                                "where" => self.parse_pseudo_class_function_list("where")?,
                                "has" => self.parse_pseudo_class_function_list("has")?,
                                "nth-child" => self.parse_nth_pattern("nth-child")?,
                                "nth-last-child" => self.parse_nth_pattern("nth-last-child")?,
                                "nth-of-type" => self.parse_nth_pattern("nth-of-type")?,
                                "nth-last-of-type" => self.parse_nth_last_of_type_pattern()?,
                                "lang" => self.parse_lang(),
                                "dir" => self.parse_dir(),
                                // `:host(<compound-selector>)` / `:host-context(<compound-selector>)`
                                // （CSS Scoping §3/§4）：宿主段函数形态（45 号 shadow-dom-rendering M1）。
                                "host" => self.parse_host_function_arg()?,
                                "host-context" => self.parse_host_context_function_arg()?,
                                // `:state(<ident>)`（HTML §custom-state-pseudo-class，k211）。
                                "state" => self.parse_state_function_arg()?,
                                _ => {
                                    // 未知函数伪类（如 `:foo(...)`）使选择器非法：整块消耗参数
                                    //（含 Function token 的 `(`）后再判非法，避免参数碎片化泄漏。
                                    if !Self::is_known_function_pseudo_class(&name) {
                                        self.consume_balanced_function_args();
                                        return None;
                                    }
                                    PseudoClassSelector::Simple(name)
                                }
                            };
                            subclass_selectors.push(SubclassSelector::PseudoClass(pseudo));
                        } else {
                            // CSS2 允许单冒号伪元素语法：:before/:after/:first-letter/:first-line
                            // 等价于 CSS3 的 ::before 等（选择器规范 §7）。归为伪元素而非伪类。
                            match name.as_str() {
                                "before" | "after" | "first-letter" | "first-line" => {
                                    subclass_selectors
                                        .push(SubclassSelector::PseudoElement(PseudoElementSelector::Standard(name)));
                                }
                                // `:host` 无参形态（CSS Scoping §3）：host 段专用 AST 变体。
                                "host" => {
                                    subclass_selectors
                                        .push(SubclassSelector::PseudoClass(PseudoClassSelector::Host(None)));
                                }
                                _ => {
                                    // 未知简单伪类（如 `:invalidPseudoClass`）使选择器非法
                                    if !Self::is_known_simple_pseudo_class(&name) {
                                        return None;
                                    }
                                    subclass_selectors
                                        .push(SubclassSelector::PseudoClass(PseudoClassSelector::Simple(name)));
                                }
                            }
                        }
                    } else if let Token::Function(name) = self.peek().clone() {
                        // 函数伪类（Function token 形式，tokenizer 直接产生 Function）。
                        // 函数名 ASCII 大小写不敏感（CSS Syntax §5），归一化为小写（同上）。
                        let name = name.to_ascii_lowercase();
                        // 缀后门：Slotted 之后 Function token 形式伪类（`:is(...)` 等）
                        // 同样非法（与 Ident+LParen 分支同口径）。
                        if slotted_seen {
                            return None;
                        }
                        self.advance(); // 消耗 Function token（已包含 '('）
                        let pseudo = match name.as_str() {
                            "not" => self.parse_pseudo_class_function_list("not")?,
                            "is" => self.parse_pseudo_class_function_list("is")?,
                            "where" => self.parse_pseudo_class_function_list("where")?,
                            "has" => self.parse_pseudo_class_function_list("has")?,
                            "nth-child" => self.parse_nth_pattern("nth-child")?,
                            "nth-last-child" => self.parse_nth_pattern("nth-last-child")?,
                            "nth-of-type" => self.parse_nth_pattern("nth-of-type")?,
                            "nth-last-of-type" => self.parse_nth_last_of_type_pattern()?,
                            "lang" => self.parse_lang(),
                            "dir" => self.parse_dir(),
                            // `:host(...)` / `:host-context(...)`（同 Ident+`(` 分支）。
                            "host" => self.parse_host_function_arg()?,
                            "host-context" => self.parse_host_context_function_arg()?,
                            // `:state(<ident>)`（HTML §custom-state-pseudo-class，k211）。
                            "state" => self.parse_state_function_arg()?,
                            _ => {
                                // 未知函数伪类（Function token 形式）使选择器非法：整块消耗参数
                                //（Function token 的 `(` 已含）后再判非法，避免参数碎片化泄漏。
                                if !Self::is_known_function_pseudo_class(&name) {
                                    self.consume_balanced_function_args();
                                    return None;
                                }
                                PseudoClassSelector::Simple(name)
                            }
                        };
                        subclass_selectors.push(SubclassSelector::PseudoClass(pseudo));
                    }
                }
                // CSS 嵌套选择器 `&`（可出现在复合选择器任意位置：`&`、`&.cls`、`div&`、`&:is()`）。
                // 解析为 SubclassSelector::Nesting 标记，由 compile 算法（compile_style_rule）
                // 替换为父级化合物；非嵌套上下文（顶层）的 `&` 由 desugar 解析为 `:scope`。
                Token::Delim('&') => {
                    subclass_selectors.push(SubclassSelector::Nesting);
                    self.advance();
                }
                _ => break,
            }
        }

        // 如果没有类型选择器也没有子类选择器，返回 None
        if type_selector.is_none() && subclass_selectors.is_empty() {
            None
        } else {
            Some(CompoundSelector {
                type_selector,
                subclass_selectors,
            })
        }
    }

    /// 解析函数伪类选择器列表（:not()、:is()、:where()）。
    ///
    /// 调用前已消耗 `(`。
    fn parse_pseudo_class_function_list(&mut self, name: &str) -> Option<PseudoClassSelector> {
        // Selectors L4：:is()/:where()/:has() 取 forgiving selector list（无效选择器跳过而非吞整列表）；
        // :not() 与 nth `of S` 取普通列表（无效即停）。
        let forgiving = matches!(name, "is" | "where" | "has");
        let selectors = self.consume_selector_list_for_function(forgiving);

        // 消耗右括号
        if matches!(self.peek(), Token::RParen) {
            self.advance();
        }

        // CSS Selectors L4：:is/:where/:not/:has 参数不得含伪元素——含则整函数（连同所在
        // 选择器）非法。伪元素在这些 functional pseudo-class 中是 contextually invalid，使整个
        // 函数失效（非 forgiving-skip——forgiving 仅跳过未知/非法选择器，伪元素是更强的约束）。
        // driving: contextually-invalid-selectors-002 `:is(*, ::before)`（应不匹配、零特异性）。
        if selectors_contain_pseudo_element(&selectors) {
            return None;
        }

        let pseudo = match name {
            "not" => PseudoClassSelector::Not(selectors),
            "is" => PseudoClassSelector::Is(selectors),
            "where" => PseudoClassSelector::Where(selectors),
            "has" => PseudoClassSelector::Has(selectors),
            _ => PseudoClassSelector::Simple(name.to_string()),
        };
        Some(pseudo)
    }

    /// 解析 `:host(<compound-selector>)` 参数（CSS Scoping §3：spec 语法单化合物选择器，
    /// https://drafts.csswg.org/css-scoping/#host-selector）。调用前已消耗 `(`。
    /// 列表长度 ≠ 1 或选择器含组合器链（非单化合物）→ 整选择器非法（同未知函数伪类
    /// 路径返回 None，残余 token 由 `consume_balanced_function_args` 收口前已耗尽 `)`）。
    fn parse_host_function_arg(&mut self) -> Option<PseudoClassSelector> {
        let selectors = self.consume_selector_list_for_function(false);
        if matches!(self.peek(), Token::RParen) {
            self.advance();
        }
        if selectors.len() != 1 || selectors[0].complex.parts.len() != 1 {
            return None;
        }
        Some(PseudoClassSelector::Host(Some(selectors)))
    }

    /// 解析 `:host-context(<compound-selector>)` 参数（CSS Scoping §4，语法约束同
    /// [`Self::parse_host_function_arg`]）。调用前已消耗 `(`。
    fn parse_host_context_function_arg(&mut self) -> Option<PseudoClassSelector> {
        let selectors = self.consume_selector_list_for_function(false);
        if matches!(self.peek(), Token::RParen) {
            self.advance();
        }
        if selectors.len() != 1 || selectors[0].complex.parts.len() != 1 {
            return None;
        }
        Some(PseudoClassSelector::HostContext(selectors))
    }

    /// 解析 `:state(<ident>)` 实参（HTML §custom-state-pseudo-class，k211）。
    ///
    /// 文法 = 恰一个 ident token + `)`（tokenize 阶段已消解 `\` 转义——`\(escaped\ state`
    /// 到值为 `(escaped state` 的单 Ident；`16px` 产 Dimension token、`foo bar` 两 token、
    /// 空参/`=` 等 非 Ident 形均整选择器非法，同未知函数伪类 None 口径）。值存转义消解后
    /// 的 ident（匹配面与 states 成员直接比对；序列化由 css_wire 按
    /// [`crate::serialize_css_ident`] 重转义还 canonical 形）。
    /// https://html.spec.whatwg.org/multipage/custom-elements.html#custom-state-pseudo-class
    fn parse_state_function_arg(&mut self) -> Option<PseudoClassSelector> {
        self.skip_whitespace();
        let value = match self.peek().clone() {
            Token::Ident(v) => v,
            _ => return None,
        };
        self.advance();
        self.skip_whitespace();
        if !matches!(self.peek(), Token::RParen) {
            return None;
        }
        self.advance();
        Some(PseudoClassSelector::State(value))
    }

    /// 为函数伪类内部消耗选择器列表。
    ///
    /// `forgiving=true`（:is/:where/:has）时，遇无效选择器跳过其残余到下一个逗号或 `)`，
    /// 继续解析后续选择器（spec 的 forgiving selector list）；`false`（:not、nth `of S`）时，
    /// 遇无效即停（普通选择器列表）。
    fn consume_selector_list_for_function(&mut self, forgiving: bool) -> Vec<Selector> {
        let mut selectors = Vec::new();

        loop {
            self.skip_whitespace();

            if matches!(self.peek(), Token::RParen | Token::Eof) {
                break;
            }

            let arg_start = self.pos;
            match self.consume_selector(false) {
                Some(sel) => selectors.push(sel),
                None => {
                    if !forgiving {
                        break;
                    }
                    // forgiving：跳过无效选择器残余到逗号或 `)`（不消耗目标 token）。
                    // CSS Nesting：若被跳过的参数含 `&`（如 `:is(.a, !&)`、`:is(.a, :unknown(&))`），
                    // 注入一个 bare-`&` 标记选择器——使外层嵌套按**显式嵌套**去糖（& 替换父级），
                    // 而非隐式后代前缀。这样 `:is(.a, !&)` → `:is(.a, <父级>)` 直接匹配 .a，
                    // 而非 `<父级> :is(.a)`（父级不存在则永不匹配）。driving: nest-containing-forgiving。
                    // 扫描从 arg_start（consume_selector 之前）到 skip 后——覆盖 consume_compound
                    // 已整块消耗的未知函数参数内的 `&`（如 `:unknown(div,&)`）。
                    self.skip_to_comma_or_rparen();
                    let scan_end = self.pos;
                    let had_amp = self
                        .tokens
                        .get(arg_start..scan_end)
                        .is_some_and(|toks| toks.iter().any(|t| matches!(t, Token::Delim('&'))));
                    if had_amp {
                        selectors.push(amp_selector());
                    }
                    // 若停在 `)`/EOF（无后续逗号），结束
                    if !matches!(self.peek(), Token::Comma) {
                        break;
                    }
                }
            }

            // 成功选择器后，或 forgiving 恢复停在逗号后：消耗逗号继续
            self.skip_whitespace();
            if matches!(self.peek(), Token::Comma) {
                self.advance();
                continue;
            }

            break;
        }

        selectors
    }

    /// 跳过 token 直到遇到 `,`、`)` 或 EOF（不消耗目标 token）。用于 forgiving 选择器列表恢复。
    fn skip_to_comma_or_rparen(&mut self) {
        while !matches!(self.peek(), Token::Comma | Token::RParen | Token::Eof) {
            self.advance();
        }
    }

    /// 消耗「`(` 已消费」（含 Function token 的 `name(`）的函数参数到匹配的 `)`。
    /// 用于未知函数伪类失败时**整块**跳过参数——避免参数内的逗号/`&` 碎片化（旧实现 `return None`
    /// 后由 `skip_to_comma_or_rparen` 接手，遇参数内首个 `,`/`)` 即停，泄漏 `:is(.a, :unknown(b,c))`
    /// 的内层 `c` 为 :is 成员；且无法扫描到 `:unknown(div,&)` 内的 `&`）。driving: nest-containing-forgiving。
    fn consume_balanced_function_args(&mut self) {
        let mut depth: i32 = 1; // `(` 已消费
        while depth > 0 {
            match self.peek() {
                Token::Eof => return,
                Token::LParen | Token::LBracket | Token::Function(_) => {
                    depth += 1;
                    self.advance();
                }
                Token::RParen | Token::RBracket => {
                    depth -= 1;
                    self.advance();
                }
                _ => self.advance(),
            }
        }
    }

    /// 解析 nth 函数模式（:nth-child、:nth-last-child、:nth-of-type）。
    ///
    /// 调用前已消耗 `(`。`:nth-child`/`:nth-last-child` 支持 Selectors L4 的 `of S`
    /// 选择器参数；`:nth-of-type`/`:nth-last-of-type` 不支持 `of S`（出现 `of` → 非法）。
    /// 非法 An+B 或 `of` 后空选择器列表 → 返回 None（选择器非法 → 整条规则丢弃）。
    fn parse_nth_pattern(&mut self, name: &str) -> Option<PseudoClassSelector> {
        match name {
            "nth-child" | "nth-last-child" => {
                let (pattern, of_selectors) = self.parse_nth_with_optional_of()?;
                Some(if of_selectors.is_empty() {
                    if name == "nth-child" {
                        PseudoClassSelector::NthChild(pattern)
                    } else {
                        PseudoClassSelector::NthLastChild(pattern)
                    }
                } else if name == "nth-child" {
                    PseudoClassSelector::NthChildOf(pattern, of_selectors)
                } else {
                    PseudoClassSelector::NthLastChildOf(pattern, of_selectors)
                })
            }
            _ => Some(PseudoClassSelector::NthOfType(self.parse_nth_expression()?)),
        }
    }

    /// 解析 nth 表达式，并可选地解析 L4 `of S` 选择器列表（消耗到 `)`）。
    ///
    /// An+B 用 [`consume_an_plus_b`] 严格校验；`of` 后选择器列表为空 → None（非法）。
    fn parse_nth_with_optional_of(&mut self) -> Option<(NthPattern, Vec<Selector>)> {
        let pattern = self.consume_an_plus_b()?;

        // 检测可选 `of S`（consume_an_plus_b 已停在 `)`/`of`/EOF，可能停在 of 前的空白上）
        let saved = self.pos;
        self.skip_whitespace();
        let of_selectors = if matches!(self.peek(), Token::Ident(s) if s.eq_ignore_ascii_case("of")) {
            self.advance(); // 消耗 of
            let sels = self.consume_selector_list_for_function(false);
            if sels.is_empty() {
                return None;
            }
            sels
        } else {
            self.pos = saved; // 回退空白
            Vec::new()
        };

        // 消耗右括号
        if matches!(self.peek(), Token::RParen) {
            self.advance();
        }
        Some((pattern, of_selectors))
    }

    /// 解析 nth-last-of-type 函数模式（消耗到 `)`）。
    fn parse_nth_last_of_type_pattern(&mut self) -> Option<PseudoClassSelector> {
        Some(PseudoClassSelector::NthLastOfType(self.parse_nth_expression()?))
    }

    /// 解析 nth 表达式（:nth-of-type / :nth-last-of-type 路径）。
    /// of-type 系不支持 `of S`：An+B 后出现 `of` → None（非法）。
    fn parse_nth_expression(&mut self) -> Option<NthPattern> {
        let pattern = self.consume_an_plus_b()?;
        let saved = self.pos;
        self.skip_whitespace();
        if matches!(self.peek(), Token::Ident(s) if s.eq_ignore_ascii_case("of")) {
            return None; // of-type 不支持 of
        }
        self.pos = saved;
        if matches!(self.peek(), Token::RParen) {
            self.advance();
        }
        Some(pattern)
    }

    /// 从 token 流解析 An+B（CSS Values §7.1.1）。
    ///
    /// 消耗 An+B token 与其后空白，停在 `)` / `of` 关键字 / EOF（of 不消耗，且回退其前空白
    /// 以便上层 of 检测统一）。非法形式（如 `1 n`、`even .x`、`of`、`n-1of`、`+`、空）→ None。
    fn consume_an_plus_b(&mut self) -> Option<NthPattern> {
        self.skip_whitespace();
        // (a, 粘合在 token 内的 B)。粘合形式见 parse_n_ident / parse_dim_unit（tokenizer 把
        // `n-1` 粘进 ident/dimension 单位，因 `-` 是 name-char）。
        let (a, glued_b) = match self.peek().clone() {
            Token::Ident(s) => {
                let l = s.to_ascii_lowercase();
                if l == "odd" {
                    self.advance();
                    return self.finish_an_plus_b(2, 1);
                }
                if l == "even" {
                    self.advance();
                    return self.finish_an_plus_b(2, 0);
                }
                let (a, b) = Self::parse_n_ident(&l)?;
                self.advance();
                (a, b)
            }
            Token::Dimension(v, ref unit) => {
                let (a, b) = Self::parse_dim_unit(v, unit)?;
                self.advance();
                (a, b)
            }
            Token::Delim('+') => {
                // `+n` / `+n-1` 形式（`+` 后跟 ident n...；`+2n` 会被 tokenizer 合成 Dimension，不落此）
                self.advance();
                self.skip_whitespace();
                match self.peek().clone() {
                    Token::Ident(s) => {
                        let (a, b) = Self::parse_n_ident(&s.to_ascii_lowercase())?;
                        self.advance();
                        (a, b)
                    }
                    _ => return None,
                }
            }
            Token::Number(v, _) => {
                // 纯整数 B（无 n）。`An` 形式由 tokenizer 合成 Dimension，不会落此。
                self.advance();
                return self.finish_an_plus_b(0, v as i32);
            }
            _ => return None,
        };

        // n-form：粘合 B 已在 token 内 → 直接收尾；否则消耗可选的独立 B token
        match glued_b {
            Some(b) => self.finish_an_plus_b(a, b),
            None => self.consume_nth_b(a),
        }
    }

    /// 解析 n-form ident（无数值系数）：`n` / `-n` / `+n` / `n-1` / `-n-1` / `n+2`...
    /// 返回 (a, Option<b>)。b 仅当 tokenizer 把 `-<int>`/`+<int>` 粘进 ident 时存在。
    /// 输入须为小写。非法（如 `n-1of`、`even`、`of`）→ None。
    fn parse_n_ident(s: &str) -> Option<(i32, Option<i32>)> {
        let (sign, rest) = if let Some(r) = s.strip_prefix('+') {
            (1, r)
        } else if let Some(r) = s.strip_prefix('-') {
            (-1, r)
        } else {
            (1, s)
        };
        let rest = rest.strip_prefix('n')?;
        if rest.is_empty() {
            return Some((sign, None));
        }
        // 剩余须为 signed-integer（如 "-1"、"+3"），否则非法（如 "-1of"）
        let b: i32 = rest.parse().ok()?;
        Some((sign, Some(b)))
    }

    /// 解析 n-dimension 的单位：value 是系数 a，unit 是 `n` 或 `n<signed-int>`
    ///（tokenizer 把 `2n-1` 粘成 Dimension(2,"n-1")）。返回 (a, Option<b>)。非法 → None。
    fn parse_dim_unit(value: f64, unit: &str) -> Option<(i32, Option<i32>)> {
        let l = unit.to_ascii_lowercase();
        if l == "n" {
            return Some((value as i32, None));
        }
        let rest = l.strip_prefix('n')?;
        let b: i32 = rest.parse().ok()?;
        Some((value as i32, Some(b)))
    }

    /// An+B 的 B 部分（n-form 之后）。消耗可选 `<signed-integer>` 或 `['+'|'-'] <signless-integer>`。
    fn consume_nth_b(&mut self, a: i32) -> Option<NthPattern> {
        let saved = self.pos;
        self.skip_whitespace();
        match self.peek().clone() {
            Token::RParen | Token::Eof => Some(NthPattern { a, b: 0 }),
            Token::Ident(s) if s.eq_ignore_ascii_case("of") => {
                self.pos = saved; // 回退空白，让上层 of 检测定位
                Some(NthPattern { a, b: 0 })
            }
            Token::Number(v, _) => {
                let b = v as i32;
                self.advance();
                self.finish_an_plus_b(a, b)
            }
            Token::Delim('+') | Token::Delim('-') | Token::Ident(_) if Self::is_nth_sign(self.peek()) => {
                // `['+'|'-'] <signless-integer>`：`+` 为 Delim，孤立 `-` 为 Ident
                //（tokenizer 把不跟数字/标识符的 `-` 作 Ident("-")）。
                let neg =
                    matches!(self.peek(), Token::Delim('-')) || matches!(self.peek(), Token::Ident(s) if s == "-");
                self.advance();
                self.skip_whitespace();
                match self.peek() {
                    Token::Number(v, _) => {
                        let b = if neg { -(*v as i32) } else { *v as i32 };
                        self.advance();
                        self.finish_an_plus_b(a, b)
                    }
                    _ => None,
                }
            }
            _ => None, // 残余非法 token（如 `2n.x` 的 `.`、`n + of` 的 `of`）
        }
    }

    /// An+B 中的 `+`/`-` 符号判定：Delim('+')/Delim('-') 或孤立 Ident("+")/Ident("-")。
    fn is_nth_sign(tok: &Token) -> bool {
        matches!(tok, Token::Delim('+') | Token::Delim('-')) || matches!(tok, Token::Ident(s) if s == "+" || s == "-")
    }

    /// An+B 结束校验：An+B 完成后须紧跟 `)` / `of` / EOF（空白可 intervening）。
    /// 成功时若停在 `of`，回退其前空白以便上层 of 检测统一；停在 `)`/EOF 则保持。
    fn finish_an_plus_b(&mut self, a: i32, b: i32) -> Option<NthPattern> {
        let saved = self.pos;
        self.skip_whitespace();
        match self.peek() {
            Token::RParen | Token::Eof => Some(NthPattern { a, b }),
            Token::Ident(s) if s.eq_ignore_ascii_case("of") => {
                self.pos = saved; // 回退空白
                Some(NthPattern { a, b })
            }
            _ => None, // 残余非法 token（如 `even .x` 的 `.`、`1 n` 的 `n`、`2px)` 的 px 已在 Dimension 排除）
        }
    }

    /// 解析 `:lang()` 函数（CSS Selectors L4 §14）。
    ///
    /// 调用前已消耗 `(`。取逗号分隔的语言范围列表，每项为 ident、string 或 BCP 47 通配
    /// （`*`、`*-CA`），以 `)` 结束。修复前仅读单项后只在紧跟 `)` 时消耗它，`:lang(en, fr)`
    /// 的 `,` 致 `)` 未消耗 → 残余 token 吞规则（R2204/R2208 同族 bug）。
    fn parse_lang(&mut self) -> PseudoClassSelector {
        let mut ranges = Vec::new();
        loop {
            self.skip_whitespace();
            let range = self.parse_lang_range();
            if !range.is_empty() {
                ranges.push(range);
            }
            self.skip_whitespace();
            match self.peek() {
                Token::Comma => {
                    self.advance();
                    continue;
                }
                Token::RParen => {
                    self.advance();
                    break;
                }
                _ => break,
            }
        }
        PseudoClassSelector::Lang(ranges)
    }

    /// 读取单个 `:lang()` 语言范围（直到 `,` 或 `)`）。范围为 BCP 47 子标签序列（`-` 分隔），
    /// 子标签可为 `*`（通配）或 ident 字符；quoted string 取整体。`*-CA` 经 tokenizer 为
    /// `Delim('*')` + `Ident("-CA")`，逐 token 累加得 `"*-CA"`。
    fn parse_lang_range(&mut self) -> String {
        let mut s = String::new();
        loop {
            match self.peek().clone() {
                Token::String(t) => {
                    self.advance();
                    return t;
                }
                Token::Delim(c) if c == '*' || c == '-' => {
                    self.advance();
                    s.push(c);
                }
                Token::Ident(t) => {
                    self.advance();
                    s.push_str(&t);
                }
                _ => break,
            }
        }
        s
    }

    /// 解析 `:dir(ltr|rtl)` 参数。调用前已消耗 `(`，本方法消耗参数标识与 `)`。
    /// 参数归一化为小写（HTML `dir` 属性值 ASCII 大小写不敏感）。
    fn parse_dir(&mut self) -> PseudoClassSelector {
        self.skip_whitespace();

        let dir = match self.peek().clone() {
            Token::Ident(s) => {
                self.advance();
                s.to_ascii_lowercase()
            }
            _ => String::new(),
        };

        self.skip_whitespace();

        // 消耗右括号
        if matches!(self.peek(), Token::RParen) {
            self.advance();
        }

        PseudoClassSelector::Dir(dir)
    }

    /// 消耗属性选择器。
    ///
    /// 调用前已消耗 `[`。
    fn consume_attribute_selector(&mut self) -> Option<AttributeSelector> {
        self.skip_whitespace();

        // 命名空间前缀形态（k38393，CSS Namespaces §css-attr-selectors——类型选择器
        // R3757 同构：`*|name` 任意 ns、`|name` null ns、`prefix|name` 经
        // `namespace_prefixes` 解析期绑定，未注册前缀整条选择器非法（返回 None，
        // 调用方丢整条规则）。`|=`/`*=` 等运算符词法层已是独立 token（DashMatch/
        // SubstringMatch），此处 Delim('|')/Delim('*') 必为前缀分隔非运算符。
        // Ident 首段仅在紧随 Delim('|') 时作前缀，否则即属性名（Bare 形）。
        let (namespace, name) = match self.peek().clone() {
            Token::Delim('*') => {
                self.advance();
                if !matches!(self.peek(), Token::Delim('|')) {
                    self.skip_to_rbracket();
                    return None;
                }
                self.advance();
                (AttrNamespace::AnyNs, self.consume_attr_local_name()?)
            }
            Token::Delim('|') => {
                self.advance();
                (AttrNamespace::NoNs, self.consume_attr_local_name()?)
            }
            Token::Ident(p) => {
                self.advance();
                if matches!(self.peek(), Token::Delim('|')) {
                    self.advance();
                    match self.namespace_prefixes.get(&p).cloned() {
                        Some(url) => (AttrNamespace::Url(url), self.consume_attr_local_name()?),
                        None => {
                            self.skip_to_rbracket();
                            return None;
                        }
                    }
                } else {
                    (AttrNamespace::Bare, p)
                }
            }
            _ => {
                // 跳到 ] 并返回 None
                self.skip_to_rbracket();
                return None;
            }
        };

        self.skip_whitespace();

        // 检查匹配器
        let matcher = match self.peek() {
            Token::RBracket => {
                // [attr] — 属性存在
                self.advance();
                return Some(AttributeSelector {
                    name,
                    namespace,
                    matcher: AttributeMatcher::Exists,
                    case: AttrCaseModifier::Default,
                });
            }
            Token::Delim('=') => {
                // [attr=val]
                self.advance();
                self.skip_whitespace();
                let val = self.consume_attribute_value();
                AttributeMatcher::Exact(val)
            }
            Token::IncludeMatch => {
                // [attr~=val]
                self.advance();
                self.skip_whitespace();
                let val = self.consume_attribute_value();
                AttributeMatcher::Includes(val)
            }
            Token::DashMatch => {
                // [attr|=val]
                self.advance();
                self.skip_whitespace();
                let val = self.consume_attribute_value();
                AttributeMatcher::DashMatch(val)
            }
            Token::PrefixMatch => {
                // [attr^=val]
                self.advance();
                self.skip_whitespace();
                let val = self.consume_attribute_value();
                AttributeMatcher::Prefix(val)
            }
            Token::SuffixMatch => {
                // [attr$=val]
                self.advance();
                self.skip_whitespace();
                let val = self.consume_attribute_value();
                AttributeMatcher::Suffix(val)
            }
            Token::SubstringMatch => {
                // [attr*=val]
                self.advance();
                self.skip_whitespace();
                let val = self.consume_attribute_value();
                AttributeMatcher::Substring(val)
            }
            _ => {
                // 刀k38395：name 位后既非运算符亦非 `]` ＝ junk（`[foo i]`、
                // `[i foo='bar']` 首段残 i、`[foo/**/i]` 注释剥后同形）——
                // selectors-4 §attribute-selectors 文法 name 位后仅运算符或
                // `]`。旧返 Some(Exists) 把 junk 名漏成存在判定＝qSA 不抛 /
                // CSSOM 误收规则。整段弃（None → 调用方丢整条规则）。
                self.skip_to_rbracket();
                return None;
            }
        };

        // Selectors Level 4：取值后可选空白 + `i`/`s` 大小写修饰符 + 可选空白再 `]`。
        // 修复前各 matcher arm 自行「紧跟 ] 才消耗 ]」，遇 `i`/`s` 时 ] 不消耗 → 残余
        // `i` `]` 破坏选择器解析、整条规则被丢（driving: attribute_case_flag）。现统一在
        // 取值后消耗修饰符与 ]。`i` → Insensitive、`s` → Sensitive、缺省 → Default。
        self.skip_whitespace();
        let case = self.consume_attr_case_flag();
        self.skip_whitespace();
        if !matches!(self.peek(), Token::RBracket) {
            // 刀k38395：flag 位后必须紧接 `]`（selectors-4 §attribute-selectors：
            // value 后至多一个 flag ident 随后 `]`）——`[foo='bar' i {}]`、
            // `{i}`、`{} i`、`[] i`、`1i`、`'i'`、url(i) 族 junk 形整条选择器
            // 非法（旧静默吞残余返 Some ＝ 误收规则/qSA 不抛）。
            self.skip_to_rbracket();
            return None;
        }
        self.advance();
        Some(AttributeSelector {
            name,
            namespace,
            matcher,
            case,
        })
    }

    /// 消耗 ns 前缀后的属性 local name（k38393）——非 Ident 即选择器段非法。
    fn consume_attr_local_name(&mut self) -> Option<String> {
        match self.peek().clone() {
            Token::Ident(n) => {
                self.advance();
                Some(n)
            }
            _ => {
                self.skip_to_rbracket();
                None
            }
        }
    }

    /// Selectors Level 4：消耗属性选择器值后可选的大小写修饰符（`i`/`s`）。
    /// `i`/`I` → [`AttrCaseModifier::Insensitive`]，`s`/`S` → [`AttrCaseModifier::Sensitive`]，
    /// 无修饰符 → [`AttrCaseModifier::Default`]。
    fn consume_attr_case_flag(&mut self) -> AttrCaseModifier {
        if let Token::Ident(s) = self.peek().clone()
            && (s == "i" || s == "I" || s == "s" || s == "S")
        {
            self.advance();
            match s.as_str() {
                "i" | "I" => AttrCaseModifier::Insensitive,
                _ => AttrCaseModifier::Sensitive,
            }
        } else {
            AttrCaseModifier::Default
        }
    }

    /// 消耗属性选择器的值。
    fn consume_attribute_value(&mut self) -> String {
        match self.peek().clone() {
            Token::Ident(s) => {
                self.advance();
                s
            }
            Token::String(s) => {
                self.advance();
                s
            }
            Token::Delim(c) => {
                // 处理以非标识符字符开头的值（如 .pdf）
                let mut val = c.to_string();
                self.advance();
                // 继续收集后续的标识符部分
                loop {
                    match self.peek() {
                        Token::Ident(s) => {
                            val.push_str(s);
                            self.advance();
                        }
                        Token::Delim('.') => {
                            val.push('.');
                            self.advance();
                        }
                        Token::Number(n, _) => {
                            val.push_str(&n.to_string());
                            self.advance();
                        }
                        _ => break,
                    }
                }
                val
            }
            Token::Number(n, _) => {
                self.advance();
                // 可能后面跟着标识符（如数字+单位）
                let mut val = n.to_string();
                if let Token::Ident(unit) = self.peek().clone() {
                    val.push_str(&unit);
                    self.advance();
                }
                val
            }
            _ => String::new(),
        }
    }

    /// 跳到右方括号。
    fn skip_to_rbracket(&mut self) {
        while !matches!(self.peek(), Token::RBracket | Token::Eof) {
            self.advance();
        }
        if matches!(self.peek(), Token::RBracket) {
            self.advance();
        }
    }

    /// 消耗畸形声明：读到 `;` / `}` / EOF，期间尊重 `()` / `[]` / `{}` 嵌套块
    ///（嵌套块内的 `;` / `}` 不作终止符）。CSS 2.1 §4.2「Malformed declarations」错误恢复。
    ///
    /// 调用方（`consume_declaration_block`）保证进入时当前 token **非** `;` / `}` / EOF
    ///（均已在上游分别处理），故首 token 必被本函数消耗，保证解析进度、避免死循环。
    /// 典型场景（driving: core-syntax-001）：`test { :nested; color: yellow; } : junk;`
    ///——`test` 后非 `:` 而是 `{`，整个 `{...}` 块 + trailing `: junk` 须作为一条畸形声明
    /// 整体跳过（块内 `;`/`}` 受嵌套保护不提前终止），否则块内 `color/background` 会泄漏
    /// 进外层规则、且外层块会在嵌套 `}` 处提前关闭。
    fn skip_malformed_declaration(&mut self) {
        let mut depth: i32 = 0;
        loop {
            match self.peek() {
                Token::Eof => return,
                Token::Semicolon | Token::RBrace if depth == 0 => return,
                Token::LParen | Token::LBracket | Token::LBrace => {
                    depth += 1;
                    self.advance();
                }
                Token::RParen | Token::RBracket | Token::RBrace => {
                    depth = (depth - 1).max(0);
                    self.advance();
                }
                _ => self.advance(),
            }
        }
    }

    /// 消耗一个平衡块：当前 token 须是开块符（`{` / `(` / `[`），消耗到匹配闭块符，
    /// 期间所有开块符 `+1`、闭块符 `-1`（统一计数，足以跳过畸形区域；token 级别字符串/
    /// 转义已由 tokenizer 处理）。depth 回到 0 即返回。
    fn skip_simple_block(&mut self) {
        let mut depth: i32 = 0;
        loop {
            match self.peek() {
                Token::Eof => return,
                // Function token（`f(` 词法形）与 LParen/LBracket 同类计深——其隐含 `(` 的
                // 配对 `)` 由 RParen 臂闭合；漏计会把 `var(--x)` 的 `)` 当块终止（畸形
                // qualified rule 恢复提前结束 → 残余 `}` 成为游离右括号级联吞后随规则，
                // driving: css-mixins mixin 体级声明恢复 `--my-color: green; … @result
                // { color: var(--my-color); }`）。
                Token::LBrace | Token::LParen | Token::LBracket | Token::Function(_) => {
                    depth += 1;
                    self.advance();
                }
                Token::RBrace | Token::RParen | Token::RBracket => {
                    depth -= 1;
                    self.advance();
                    if depth <= 0 {
                        return;
                    }
                }
                _ => self.advance(),
            }
        }
    }

    /// 畸形 qualified rule 错误恢复（CSS 2.1 §4.2「Malformed statements」/ CSS Syntax L3
    /// consume_a_qualified_rule）：消耗 prelude 残余直到非嵌套的 `{`（消耗其 `{...}` 块）
    /// 或 `;`/EOF。prelude 内的 `()`/`[]` 块**整块跳过**（块内 `{`/`}` 不提前终止）。
    ///
    /// driving: matching-brackets-003 `p ( { border...; } p { background...; } ) p { color:red }`
    ///——`p (` 选择器后非 `{`，`(...)` 块内含 `{...}`/`p {...}`，须把整个 `(...)` 作 prelude
    /// 一部分整块消耗，再到真 `{`（规则 3 的块），整条作为一条畸形 qualified rule 丢弃
    ///（prelude `p(...)p` 非法），故规则 3 不应用，`<p>` 保持规则 1 的 green。
    /// R3757：消耗 `@namespace <prefix>? <url>;`（CSS Namespaces 3 §5）并注册前缀。
    /// - 无前缀（`@namespace "url";`）→ default namespace（存空键）。
    /// - URL 取 String token 或非函数 `url(...)` token 内容。
    /// - 语句以 `;` 结束；畸形（无 URL/无 `;`）→ 消耗至 `;`/块/EOF 并放弃注册。
    ///
    /// 返回是否成功消耗（以 `;` 结束）。畸形返回 false。
    /// `register=false`（序言结束后）：消耗语句但不注册前缀（R3758 整条无效语义）。
    fn consume_namespace_rule(&mut self, register: bool) -> bool {
        self.skip_whitespace();
        // 可选前缀：第一个 Ident（若其后紧跟 String/url token 则它是前缀；否则它是……
        // URL 只能是 String 或 url()，Ident 不是合法 URL → 无前缀形式下首 Ident 非法）。
        let mut prefix = String::new();
        if let Token::Ident(name) = self.peek().clone() {
            prefix = name;
            self.advance();
            self.skip_whitespace();
        }
        let url = match self.peek().clone() {
            Token::String(s) => {
                self.advance();
                s
            }
            Token::Url(u) | Token::UrlWithModifiers(u, _) => {
                // css-values-5：@import prelude 容 url 请求修饰符形（规则存活）
                self.advance();
                u
            }
            _ => {
                // 畸形：消耗至 `;` / `{...}` / EOF（同 malformed 恢复），不注册。
                self.skip_malformed_qualified_rule();
                return false;
            }
        };
        self.skip_whitespace();
        if matches!(self.peek(), Token::Semicolon) {
            self.advance();
            if register {
                self.namespace_prefixes.insert(prefix, url);
            }
            true
        } else {
            self.skip_malformed_qualified_rule();
            false
        }
    }

    /// R3757：`|` 之后消耗命名空间限定的名字部分（CSS Namespaces 3 §3.1）。
    /// `prefix` = `Some(前缀)`（`prefix|name` / `prefix|*`）或 `None`（`*|name` / `*|*`）。
    /// 未注册前缀 → `None`（整条选择器非法）；`*|` → 任意命名空间（`ns = None`）；
    /// 注册前缀 → 解析为注册 URL（`ns = Some(url)`），匹配期按元素命名空间比较。
    fn consume_namespaced_name(&mut self, prefix: Option<String>) -> Option<TypeSelector> {
        let (ns, name) = match self.peek().clone() {
            Token::Ident(name) => {
                self.advance();
                let ns = match &prefix {
                    Some(p) => Some(self.namespace_prefixes.get(p).cloned()?),
                    // `*|name` = 任意命名空间（CSS Namespaces §3.1 universal ns）。
                    None => None,
                };
                (ns, name)
            }
            Token::Delim('*') => {
                self.advance();
                let ns = match &prefix {
                    Some(p) => Some(self.namespace_prefixes.get(p).cloned()?),
                    None => None,
                };
                (ns, String::new())
            }
            _ => return None,
        };
        if name.is_empty() {
            // `prefix|*` / `*|*`：任意本地名，命名空间限定 → Universal 语义扩展。
            // 以 Namespaced + 空 name 表达（matcher 空 name = 任意本地名）。
            Some(TypeSelector::Namespaced {
                ns,
                name: String::new(),
            })
        } else {
            Some(TypeSelector::Namespaced { ns, name })
        }
    }

    fn skip_malformed_qualified_rule(&mut self) {
        loop {
            match self.peek() {
                Token::Eof => return,
                Token::Semicolon => {
                    self.advance();
                    return;
                }
                Token::LBrace => {
                    // 顶层 `{` = 规则块开始，消耗整个 {...} 块，结束恢复
                    self.skip_simple_block();
                    return;
                }
                Token::LParen | Token::LBracket => {
                    // prelude 内的 ()/[] 块：整块消耗（内部 { } 受保护）
                    self.skip_simple_block();
                }
                Token::RBrace => {
                    // 顶层多余 `}`：不消耗，返回让 parse_stylesheet 在下一轮识别
                    return;
                }
                _ => self.advance(),
            }
        }
    }

    /// 畸形 qualified rule 恢复（CSS Syntax L3 §5.3.2 consume-a-qualified-rule 语义）。
    ///
    /// 与 [`Self::skip_malformed_qualified_rule`]（at-rule 残余恢复，`;` 语句边界重同步）
    /// 的差异：qualified rule 的前奏按规范只到 `{` / EOF——`;` 与游离 `}` 都是前奏
    /// component value，**不**触发重同步；恢复须吞到下一个 `{...}` 块（含）为止。
    /// chromium 对 `garbage; body { red }` 的实证语义：body 规则被垃圾前奏整体吞掉
    ///（`;` 不拯救后随规则；一个 `{...}` 块后重同步，P4 形）。
    ///
    /// `in_block = true`（@media/@supports 等块体内，经 `consume_rules_until_rbrace`）时，
    /// 当前块深度的 `}` 是包块边界而非前奏内容：不消耗即返回，由块闭消费处理——否则
    /// 游离 `;`（如 `#a { x };` 的尾分号）会把包块 `}` 与后续规则整体级联吞掉
    ///（driving: at-supports-font-format-001）。顶层（parse_stylesheet）无包块边界，
    /// `}` 按前奏 component value 吞掉（chromium `junk1 junk2 } body { red }` 实证）。
    /// driving: font-family-invalid-characters-003（孤儿段 `foo, Ahem; } body { red }`
    /// 须整体吞掉）。
    fn skip_malformed_qualified_rule_spec(&mut self, in_block: bool) {
        if !Self::qualified_rule_spec_recovery() {
            self.skip_malformed_qualified_rule();
            return;
        }
        loop {
            match self.peek() {
                Token::Eof => return,
                // 包块边界：块体内当前深度的 `}` 终止恢复（不消耗），交还块闭处理。
                Token::RBrace if in_block => return,
                Token::LBrace => {
                    // 前奏终结：消耗整个 {...} 块（§5.3.2 块随规则整体有效或整体丢弃），
                    // 结束恢复——一个块后重同步（chromium P4 实证）。
                    self.skip_simple_block();
                    return;
                }
                Token::LParen | Token::LBracket => {
                    // 前奏内的 ()/[] 块：整块消耗（内部 { } 受保护）
                    self.skip_simple_block();
                }
                // `;` / 顶层游离 `}`：前奏 component value，吞掉继续找块（不重同步）。
                _ => self.advance(),
            }
        }
    }

    /// qualified rule 规范恢复 kill-switch（default-on）。`ZW_CSS_QRULE_SWALLOW=0` 回退
    /// `;` / `}` 重同步旧语义。
    fn qualified_rule_spec_recovery() -> bool {
        static SWITCH: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        *SWITCH.get_or_init(|| std::env::var("ZW_CSS_QRULE_SWALLOW").as_deref() != Ok("0"))
    }

    /// 消耗声明块。
    fn consume_declaration_block(&mut self) -> Vec<Declaration> {
        let mut declarations = Vec::new();

        loop {
            self.skip_whitespace();

            if matches!(self.peek(), Token::RBrace | Token::Eof) {
                break;
            }

            // 空声明 / 多余分号：直接跳过（避免传入 consume_declaration 返回 None 后
            // skip_malformed_declaration 在 `;` 处零进度导致死循环）。
            if matches!(self.peek(), Token::Semicolon) {
                self.advance();
                continue;
            }

            if let Some(decl) = self.consume_declaration() {
                declarations.push(decl);
                // consume_declaration 消耗到分号或 RBrace 前停止
                // 如果当前是分号则消耗它，否则不推进（避免吞噬 RBrace）
                if matches!(self.peek(), Token::Semicolon) {
                    self.advance();
                }
            } else {
                // 畸形声明错误恢复（CSS 2.1 §4.2）：当前 token 非 `;`/`}`/EOF，读到下一条
                // 声明边界，尊重嵌套块。旧实现仅 `advance()` 一个 token，会把 `{...}` 嵌套块
                // 内容泄漏进外层规则 + 提前关闭外层块（driving: core-syntax-001）。
                self.skip_malformed_declaration();
            }
        }

        declarations
    }

    /// 消耗单个声明。
    fn consume_declaration(&mut self) -> Option<Declaration> {
        let property = match self.peek().clone() {
            // CSS 属性名 ASCII 大小写不敏感（CSS Syntax §5「All CSS keywords are
            // case-insensitive」，规范形式为小写），下游 apply.rs / shorthand 按小写名
            // dispatch，故此处归一化为小写，否则 `bACkGRounD` 不匹配 `"background"` 致
            // 声明被丢弃（WPT case-sensitive-000/001）。
            // 但 CSS 自定义属性（`--foo`）大小写敏感（CSS Variables §2），须保留原值——
            // tokenizer 把 `--foo` 整体消费为单个 Ident（'-' 是 ident-start 字符），故
            // starts_with("--") 可区分。
            Token::Ident(name) => {
                if name.starts_with("--") || self.preserve_decl_case {
                    name
                } else {
                    name.to_ascii_lowercase()
                }
            }
            _ => return None,
        };
        self.advance();

        self.skip_whitespace();

        // 期望冒号
        if !matches!(self.peek(), Token::Colon) {
            return None;
        }
        self.advance();

        self.skip_whitespace();

        // 收集值（直到分号或花括号）
        let mut value_parts = String::new();
        let mut important = false;
        // 跟踪 () / [] / {} 嵌套：CSS Syntax L3 中，值内的简单块（函数、calc 括号、
        // custom property `{}` 块等）作为单个 component value 消费，其内部的 ; / }
        // 不应终止声明。关键场景：`font-family: test(foo, Ahem` 中未匹配的 `(` 会使
        // 后续的 `;` 和 `}` 都属于该 `(` 块，从而吞掉后续规则直到匹配的 `)`。
        let mut group_depth: i32 = 0;
        // <declaration-value> 括号配平栈（css-syntax-3 §5.4.4，刀 K276-DECLVAL）：
        // 跟踪值内 opener 类型（1=`(` 2=`[` 3=`{`，Function 同 `(`），closer 须与栈顶
        // 同型配平；closer 失配（无 opener 或 opener 异型，如 `]`、`(])`）→ 值非
        // `<declaration-value>`（K276 门仅对 custom property 丢弃——其值文法即
        // `<declaration-value>?`；标准属性交 apply 属性文法兜底，零漂移）。
        // https://drafts.csswg.org/css-syntax-3/#declaration-value
        let mut bracket_stack: Vec<u8> = Vec::new();
        let mut bracket_mismatch = false;

        // 延迟空白：仅当后续有非空白 token 时才写入空格（首尾空白 token 不入值）。
        // 这样无需末尾 trim，**保留**值内由转义产生的空白（如 `red\9` → `red\t`，
        // `red\t` ≠ 关键字 `red`，apply 拒绝→cascade R2126 丢弃，下个合法声明胜出）。
        // 原 `value_parts.trim()` 会把转义产生的空白一并剥掉（driving：escapes-014/015/016）。
        let mut pending_ws = false;
        macro_rules! flush_ws {
            () => {
                if pending_ws {
                    if !value_parts.is_empty() {
                        value_parts.push(' ');
                    }
                    pending_ws = false;
                }
            };
        }

        loop {
            match self.peek() {
                Token::Semicolon | Token::RBrace if group_depth == 0 => break,
                // Eof 是输入结束，无论嵌套深度都必须终止。否则未闭合的 ()/[] 会让
                // Eof 落入下方 `_ =>` arm：advance() 越界后 peek() 永远返回 Eof，
                // 死循环无限 `format!`+`push_str` → OOM（曾反复整垮 tmux session）。
                Token::Eof => break,
                // Function token = `ident(`，隐含一个未闭合的 `(`，需要匹配的 `)`。
                Token::Function(_) | Token::LParen | Token::LBracket | Token::LBrace => {
                    bracket_stack.push(match self.peek() {
                        Token::LBracket => 2,
                        Token::LBrace => 3,
                        _ => 1,
                    });
                    group_depth += 1;
                    flush_ws!();
                    let _ = write!(value_parts, "{}", self.peek());
                    self.advance();
                }
                Token::RParen | Token::RBracket | Token::RBrace => {
                    // 同型配平检查（失配不弹栈，mismatch 粘滞——后续 accidental
                    // 配对不洗白已发生的失配）。
                    let want = match self.peek() {
                        Token::RBracket => 2,
                        Token::RBrace => 3,
                        _ => 1,
                    };
                    if bracket_stack.last() == Some(&want) {
                        bracket_stack.pop();
                    } else {
                        bracket_mismatch = true;
                    }
                    group_depth = (group_depth - 1).max(0);
                    flush_ws!();
                    let _ = write!(value_parts, "{}", self.peek());
                    self.advance();
                }
                Token::Whitespace => {
                    pending_ws = true;
                    self.advance();
                }
                Token::Delim('!') if group_depth == 0 => {
                    self.advance();
                    self.skip_whitespace();
                    if let Token::Ident(s) = self.peek().clone()
                        && s.eq_ignore_ascii_case("important")
                    {
                        self.advance(); // 消耗 "important"
                        // CSS Syntax：`!important` 必须紧跟 `;` / `}` / EOF 才有效。若其后
                        // 还有非空白 token（如 `background: red !important fail`），整个声明
                        // 非法（driving: core-syntax-006 `background: red ! important fail`）。
                        // 旧实现此处直接 break，把 `red !important` 当有效声明，trailing `fail`
                        // 成独立坏声明——应改为把 `!important` 回填进值，使值整体无效→cascade
                        // 丢弃（与 chromium 一致：trailing token 后 !important 不生效）。
                        self.skip_whitespace();
                        if matches!(self.peek(), Token::Semicolon | Token::RBrace | Token::Eof) {
                            important = true;
                            break;
                        }
                        // 有 trailing token → !important 无效，回填值使声明整体非法
                        flush_ws!();
                        value_parts.push_str("!important");
                    } else {
                        flush_ws!();
                        value_parts.push('!');
                    }
                }
                _ => {
                    flush_ws!();
                    let _ = write!(value_parts, "{}", self.peek());
                    self.advance();
                }
            }
        }

        let value = value_parts;

        // 刀 DFN-VALID（css-mixins-1 §function-rule）声明值文法门：标准属性
        // （非 custom property——custom 属性值是任意 token 流， guaranteed-invalid
        // 只在 var() 替换期判定）声明值含 dashed-function 调用且实参文法非法
        // → 整声明丢弃（None→skip_malformed_declaration 恢复，与 css-syntax
        // 「bad declaration」同语义）。无调用词元恒真＝零漂移；验证单源
        // [`values::dashed_function`]（写面三通道共享——style-system
        // validate_decl_value 与 shim hub 臂同源）。
        // https://drafts.csswg.org/css-mixins-1/#function-rule
        if !property.starts_with("--") && !crate::dashed_function_value_valid(&value) {
            return None;
        }

        // 刀 K276-DECLVAL（css-variables-1 §2 + css-syntax-3 §5.4.4）声明值文法门：
        // custom property 值文法是 `<declaration-value>?`——括号须同型配平，closer
        // 失配（无 opener 或 opener 异型）→ 非法 token 流 → 整声明丢弃
        //（None→skip_malformed_declaration 恢复，与「bad declaration」同语义；
        // 驱动：test_variable_legal_values unbalanced 五形 `]`/`)`/`(])`/`[)]`/`(})`）。
        // 标准属性不在此扩大丢弃面（closer 失配值由 apply 属性文法拒绝→cascade
        // 丢弃，observable 同）。转义/字符串字面内的 closer 由 tokenizer 归类，
        // 不入本门（`\]`→ident、`")"`→String）。
        // https://drafts.csswg.org/css-variables-1/#syntax
        if property.starts_with("--") && bracket_mismatch {
            return None;
        }

        Some(Declaration {
            property,
            value,
            important,
        })
    }
}
