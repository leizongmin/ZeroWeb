//! `CSS.registerProperty` 运行时注册表 — css-properties-values-api-1 刀（2026-11-17）。
//!
//! JS shim `CSS.registerProperty(desc)` 经 `__zw_register_property` 回调注入（校验+
//! 存储），消费面两处：
//! - gCS `--` 分支（[`super::computed_style`]）：注册属性的计算值按 syntax 分型
//!   串化（`green`+`<color>` → `rgb(0, 128, 0)`）+ 未声明时 initial-value 兜底；
//! - 动画插值通道（[`crate::animation::interpolate_property_value`] 的 `--` 臂）：
//!   WAAPI/transitions 对注册属性按 syntax 分型 lerp（`100deg`→`200deg` at .5 =
//!   `150deg`）。
//!
//! 生命周期同 [`super::js_anim_registry`]：导航/新 WebView 换代经
//! `register_dom_callbacks` 清表（文档作用域注册，spec §register-a-custom-property）。
//!
//! <https://drafts.css-houdini.org/css-properties-values-api-1/>

use std::cell::RefCell;
use std::collections::HashMap;

/// 注册失败类目（shim 侧映射为 DOMException/TypeError）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RegErrorKind {
    Type,
    Syntax,
    InvalidModification,
}

/// syntax 分量类型（§support-syntax `<syntax-component-name>`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TypeKind {
    Angle,
    Color,
    Integer,
    Length,
    LengthPercentage,
    Number,
    Percentage,
    Resolution,
    Time,
    TransformFunction,
    TransformList,
    /// `<string>`——引号字符串字面量（注册门引号文法，§5.2 support-syntax）。
    StringKind,
    /// `<custom-ident>`——ident 字面量（注册门禁 CSS 宽关键字六枚）。
    CustomIdent,
    /// `<url>`——url() 函数形（裸 ident 非法）。
    UrlKind,
    /// `<image>`——url()/gradient 族/image()/image-set()/paint()/cross-fade()/light-dark()。
    ImageKind,
}

impl TypeKind {
    fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "angle" => Self::Angle,
            "color" => Self::Color,
            "integer" => Self::Integer,
            "length" => Self::Length,
            "length-percentage" => Self::LengthPercentage,
            "number" => Self::Number,
            "percentage" => Self::Percentage,
            "resolution" => Self::Resolution,
            "time" => Self::Time,
            "transform-function" => Self::TransformFunction,
            "transform-list" => Self::TransformList,
            "string" => Self::StringKind,
            "custom-ident" => Self::CustomIdent,
            "url" => Self::UrlKind,
            "image" => Self::ImageKind,
            _ => return None,
        })
    }

    /// `from_name` 逆映射（刀 TD1 syntax 串化消费；arm 集合须同 [`TypeKind::from_name`]）。
    fn name(self) -> &'static str {
        match self {
            Self::Angle => "angle",
            Self::Color => "color",
            Self::Integer => "integer",
            Self::Length => "length",
            Self::LengthPercentage => "length-percentage",
            Self::Number => "number",
            Self::Percentage => "percentage",
            Self::Resolution => "resolution",
            Self::Time => "time",
            Self::TransformFunction => "transform-function",
            Self::TransformList => "transform-list",
            Self::StringKind => "string",
            Self::CustomIdent => "custom-ident",
            Self::UrlKind => "url",
            Self::ImageKind => "image",
        }
    }

    /// `<syntax-component-name>` 名集合——custom-ident 字面量禁用名（§support-syntax：
    /// 与任一 component-name 同名的 ident 字面量非法，`length` 裸写因此 SyntaxError）。
    fn is_component_name(name: &str) -> bool {
        matches!(
            name,
            "angle"
                | "color"
                | "integer"
                | "length"
                | "length-percentage"
                | "number"
                | "percentage"
                | "resolution"
                | "string"
                | "time"
                | "url"
                | "image"
                | "transform-function"
                | "transform-list"
                | "custom-ident"
        )
    }
}

/// 列表重复标记（§support-syntax 乘子：`+` 空格列表 / `#` 逗号列表）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ListMarker {
    Single,
    Space,
    Comma,
}

/// 单个 syntax 备选分量：typed 类型或 custom-ident 字面量（`kind: None`）。
#[derive(Debug, Clone)]
struct SyntaxComponent {
    kind: Option<TypeKind>,
    /// ident 字面量原文（kind None 时有效；`|` 组合中两侧字面量相等才可插值）。
    ident: String,
    list: ListMarker,
}

/// 解析后的 syntax 描述符。
#[derive(Debug, Clone)]
enum SyntaxDescriptor {
    /// `*`（universal：任意值，离散动画）。
    Universal,
    /// `normal`（默认：无语法约束，同 universal 离散语义）。
    Normal,
    /// `a | b | ...` 组合（单项也归此形）。
    Combined(Vec<SyntaxComponent>),
}

/// 运行时注册条目。
#[derive(Debug, Clone)]
struct RegisteredProperty {
    syntax: SyntaxDescriptor,
    /// FIXME(regprop-inherit)：inherits:true 祖先链传播 / false 父值截断未接
    /// style-system gather（运行时注册表未入 compute_styles），字段暂存待接。
    #[allow(dead_code)]
    inherits: bool,
    /// `initial-value` 原文；注册时预解析为计算形（`initial_computed`）。
    #[allow(dead_code)]
    initial: Option<String>,
    initial_computed: Option<String>,
}

thread_local! {
    /// 文档作用域注册表（线程亲和 = 渲染线程单文档语义，与 js_anim_registry ENTRIES 同形）。
    /// JS `CSS.registerProperty` 通道——重名注册 InvalidModification 拒。
    static REGISTRY: RefCell<HashMap<String, RegisteredProperty>> = RefCell::new(HashMap::new());
    /// CSS `@property` 规则通道——note_stylesheets 每代整体重建（clear+重喂），
    /// 规则删除/样式表换代检测免费获得；同源 re-registration 后者胜
    ///（§at-property-rule）。与 JS 通道分表：JS 注册不受样式表代际重建影响。
    static RULE_REGISTRY: RefCell<HashMap<String, RegisteredProperty>> = RefCell::new(HashMap::new());
}

/// 注册表换代清空（导航/新 WebView；见 [`super::callbacks`] 装载序列）。
pub(crate) fn clear_all() {
    REGISTRY.with(|r| r.borrow_mut().clear());
    RULE_REGISTRY.with(|r| r.borrow_mut().clear());
}

/// 查注册条目（规则通道优先——CSS 源 re-registration 可覆盖 JS 注册；JS 通道
/// 重名注册在 [`register`] 入口被 InvalidModification 拒，故合并视图无歧义）。
fn lookup(name: &str) -> Option<RegisteredProperty> {
    RULE_REGISTRY
        .with(|r| r.borrow().get(name).cloned())
        .or_else(|| REGISTRY.with(|r| r.borrow().get(name).cloned()))
}

/// stylesheet `@property` 规则喂入（computed_style_cache 代际重建三呼叫点与
/// cssa_registry::note_stylesheets 同挂）——at-rule 通道写 [`RULE_REGISTRY`]
///（刀 ATP R2：css-properties-values-api-1 §at-property-rule 规则注册面；
/// gCS `--` 分支 typed 串化/initial 兜底与动画插值 `--` 臂自此对 CSS 源注册
/// 生效）。整体重建语义：规则删除＝条目消失；同名重声明后者胜（CSS 源
/// re-registration 语义；与 JS registerProperty 通道 InvalidModification 拒
/// 重名分道）。规则有效性已在 css-parser 解析门（property_validate）裁决——
/// 无效规则不进 AST；此处校验为防御性双门，note 侧失败跳过不注册＝
/// "Rule not applied" 语义。
/// <https://drafts.css-houdini.org/css-properties-values-api-1/>
pub(crate) fn note_stylesheets(stylesheets: &[zero_css_parser::Stylesheet]) {
    // 每代重建：先清再喂（fix C——修复前写共享 REGISTRY 且只增不删，
    // 规则删除后注册残留、@property 离场语义失效）。
    RULE_REGISTRY.with(|r| r.borrow_mut().clear());
    for ss in stylesheets {
        for rule in &ss.rules {
            if let zero_css_parser::Rule::Property(pr) = rule {
                note_property_rule(pr);
            }
        }
    }
}

/// 单条 `@property` AST 规则 → 规则通道条目（syntax 剥引号走注册表语法门，
/// initial 走严格门预解析计算形——JS 通道 register() 同型校验，WebIDL 字典
/// 层缺省面此处分道：AST 门已保证 inherits/typed-initial 在场）。
fn note_property_rule(pr: &zero_css_parser::PropertyRule) {
    // γ4 initial-value 不确定替换函数拒（css-properties-values-api §initial-value
    // computational independence：initial-value 须计算独立——random() 等不确定
    // 替换函数 → descriptor invalid → 整条规则不注册；style-system
    // collect_registered_properties 同门）。窄门只 random 域（var()/env() 域
    // 后续刀）；函数名 ASCII 大小写不敏感。
    // <https://drafts.css-houdini.org/css-properties-values-api/#dom-csspropertyrulereventinit-initialvalue>
    if pr
        .initial_value
        .as_deref()
        .is_some_and(|iv| iv.to_ascii_lowercase().contains("random("))
    {
        return;
    }
    // syntax decl = string 字面（引号原文存储形）→ 内容剥取单源
    //（css-parser `pub use property_validate::syntax_string_content`）。
    let Some(content) = zero_css_parser::parser::syntax_string_content(&pr.syntax) else {
        return;
    };
    let Some(syntax) = parse_syntax_descriptor(&content) else {
        return;
    };
    let typed = matches!(syntax, SyntaxDescriptor::Combined(_));
    let universal = matches!(syntax, SyntaxDescriptor::Universal);
    let initial_computed = if typed {
        let Some(iv) = pr.initial_value.as_deref().map(str::trim) else {
            return;
        };
        validate_initial_strict(&syntax, iv)
    } else if universal {
        pr.initial_value
            .as_deref()
            .map(str::trim)
            .and_then(|iv| validate_initial_strict(&syntax, iv))
    } else {
        None
    };
    RULE_REGISTRY.with(|r| {
        r.borrow_mut().insert(
            pr.name.clone(),
            RegisteredProperty {
                syntax,
                inherits: pr.inherits,
                // trim 对齐 JS register() 存储形。
                initial: pr.initial_value.as_deref().map(str::trim).map(String::from),
                initial_computed,
            },
        );
    });
}

/// 注册入口（`__zw_register_property` 回调委托；WebIDL 字典转换面已在 shim 完成，
/// 此处只做 spec 校验 + 存储）。
///
/// 校验序（语料 register-property.html 锚定）：name 形 → syntax 文法 →
/// initial/inherits 配对 → 重名 [`RegErrorKind::InvalidModification`]。
pub(crate) fn register(
    name: &str,
    syntax_raw: Option<&str>,
    inherits_present: bool,
    inherits: bool,
    initial_present: bool,
    initial: Option<&str>,
) -> Result<(), (RegErrorKind, &'static str)> {
    // §register-a-custom-property 步骤 1-2：name 须 <custom-property-name>。
    if !valid_custom_property_name(name) {
        return Err((RegErrorKind::Syntax, "Invalid property name"));
    }
    // 步骤 3：syntax 文法（WebIDL 字典缺省 `*`——css-properties-values-api-1
    // PropertyDescriptor syntax = "*"；register-property-syntax-parsing 语料
    // `assert_valid(undefined, "undefined")` 锚定缺省 universal 形可带 initial）。
    let syntax_raw = syntax_raw.unwrap_or("*");
    let syntax = match parse_syntax_descriptor(syntax_raw) {
        Some(s) => s,
        None => return Err((RegErrorKind::Syntax, "Invalid syntax descriptor")),
    };
    let typed = matches!(syntax, SyntaxDescriptor::Combined(_));
    let universal = matches!(syntax, SyntaxDescriptor::Universal);
    // 步骤 4-5：typed/universal 形须显式 inherits（语料 --inherit-test-3：typed+
    // initial 缺 inherits → TypeError；normal 形可缺省——WebIDL 字典 required-when-
    // typed 面）。
    if !inherits_present && (typed || universal) {
        return Err((
            RegErrorKind::Type,
            "The inherits dictionary member is required for this syntax",
        ));
    }
    // 步骤 6-8：initial-value 配对——typed 形必有且可按 syntax 解析（§register：
    // 「If syntax is not '*' and initialValue is not present / not parseable →
    // SyntaxError」）；'*' 可省但带值须过 <declaration-value> 门；normal 形禁带
    //（语料无锚、Chrome SyntaxError 口径）。校验走注册门 strict face（刀 RP1：
    // font-relative 长度拒/% 门/calc 分型/坏 token/var() 禁——见
    // [`validate_initial_strict`]），与 lenient 计算面分离。
    let initial_computed = if typed {
        let Some(iv) = initial.filter(|v| !v.trim().is_empty()) else {
            return Err((RegErrorKind::Syntax, "initial-value is required for this syntax"));
        };
        match validate_initial_strict(&syntax, iv) {
            Some(c) => Some(c),
            None => return Err((RegErrorKind::Syntax, "initial-value does not parse for this syntax")),
        }
    } else if universal {
        match initial {
            Some(iv) if !iv.trim().is_empty() => match validate_initial_strict(&syntax, iv) {
                Some(c) => Some(c),
                None => return Err((RegErrorKind::Syntax, "initial-value does not parse for this syntax")),
            },
            _ => None,
        }
    } else if initial_present {
        return Err((RegErrorKind::Syntax, "initial-value is not allowed with normal syntax"));
    } else {
        None
    };
    // 步骤 9：重名注册 InvalidModificationError（语料 --re-register 锚定；
    // CSS 规则通道已注册同名同拒——§register-a-custom-property 对已注册名）。
    REGISTRY.with(|r| {
        let mut map = r.borrow_mut();
        if map.contains_key(name) || RULE_REGISTRY.with(|rr| rr.borrow().contains_key(name)) {
            return Err((RegErrorKind::InvalidModification, "Property is already registered"));
        }
        map.insert(
            name.to_string(),
            RegisteredProperty {
                syntax,
                inherits,
                initial: initial.map(|v| v.trim().to_string()),
                initial_computed,
            },
        );
        Ok(())
    })
}

/// 查注册条目（模块内插值/串化消费；双通道合并视图）：syntax 描述符 + initial 计算形。
fn registration_of(name: &str) -> Option<(SyntaxDescriptor, Option<String>)> {
    lookup(name).map(|p| (p.syntax, p.initial_computed))
}

/// 名是否已注册（gCS 分支路由判据，避免无条件克隆 syntax）。
pub(crate) fn registration_known(name: &str) -> bool {
    lookup(name).is_some()
}

/// 注册 syntax 是否 universal `*`（k288 IACVT 直读拦截消费——typed IACVT 走
/// 「无声明值→initial」既有兜底，universal → guaranteed-invalid ''）。
pub(crate) fn registration_is_universal(name: &str) -> bool {
    registration_of(name).is_some_and(|(s, _)| matches!(s, SyntaxDescriptor::Universal))
}

/// 注册 syntax 描述符串化（刀 TD1：shim computed typed 重ify 分型 + registered
/// append 门判据消费；未注册返 None）。Combined 形分量 `|` 并置，乘子直挂分量尾
///（`<length>+` / `<url>#`）；ident 字面量保原文大小写（spec 字面量敏感）。
pub(crate) fn syntax_of(name: &str) -> Option<String> {
    fn component_text(c: &SyntaxComponent) -> String {
        let mut s = match c.kind {
            Some(k) => format!("<{}>", k.name()),
            None => c.ident.clone(),
        };
        match c.list {
            ListMarker::Space => s.push('+'),
            ListMarker::Comma => s.push('#'),
            ListMarker::Single => {}
        }
        s
    }
    lookup(name).map(|p| match &p.syntax {
        SyntaxDescriptor::Universal => "*".to_string(),
        SyntaxDescriptor::Normal => "normal".to_string(),
        SyntaxDescriptor::Combined(comps) => comps.iter().map(component_text).collect::<Vec<_>>().join("|"),
    })
}

/// env( 记号探测（token 感知——前邻 ident 字符的 `env(` 属更长 ident/函数名，
/// 不计；supports 面占位放行用，与 [`contains_var_function`] 同向）。
#[cfg(feature = "script-runtime")]
fn contains_env_function(s: &str) -> bool {
    let lower = s.to_ascii_lowercase();
    let b = lower.as_bytes();
    (0..b.len()).any(|i| b[i..].starts_with(b"env(") && (i == 0 || !is_ident_char_byte(b[i - 1])))
}

/// k264：custom property 声明支持面（decl_supported `--` 臂消费——
/// `CSS.supports('--x', v)` 此前恒 false：tail known_properties() 不含
/// custom 名，interpolation-testcommon `'from' value should be supported`
/// 前置门全灭）。css-variables-1 §2：未注册 custom property 声明值语法面
/// 任意 <declaration-value>；注册属性（css-properties-values-api-1 §3）
/// 值按注册文法分型——取 canonicalize_value lenient 面（与计算通道同一
/// 接收域，支持面不引入第二套文法）。CSS-wide 关键字与 var()/env() 占位
/// 放行（替换/compute 通道语义，声明文法面恒受理）。calc/math 族形经
/// css-parser 型别表族判兜底（[`math_family_matches`]）。
/// <https://drafts.csswg.org/css-variables-1/#syntax>
/// <https://drafts.css-houdini.org/css-properties-values-api-1/#the-syntax-descriptor>
#[cfg(feature = "script-runtime")]
pub(crate) fn supports_declaration(prop: &str, val: &str) -> bool {
    // `--` 空名为保留名：custom property 名＝dashed-ident，恰 `--`（空名）
    // 保留——名字面拒收先于值文法。
    // <https://drafts.csswg.org/css-variables-1/#custom-property>
    // WPT css-variables variable-empty-name-reserved
    // `assert_false(CSS.supports("--", "initial"))` 锚定（k264b P2F 收口）。
    if prop == "--" {
        return false;
    }
    let v = val.trim();
    if v.is_empty() || !valid_declaration_value(v) {
        return false;
    }
    // k270：`revert-rule` 同口径（css-cascade-7 §revert-rule——revert-rule-
    // in-fallback `CSS.supports('--x:revert-rule')` 前置门驱动）。
    // <https://drafts.csswg.org/css-cascade-7/#revert-rule-keyword>
    if matches!(
        v.to_ascii_lowercase().as_str(),
        "inherit" | "initial" | "unset" | "revert" | "revert-layer" | "revert-rule"
    ) {
        return true;
    }
    // 未注册：custom property 语法上接任意有效声明值。
    let Some(p) = lookup(prop) else {
        return true;
    };
    if contains_var_function(v) || contains_env_function(v) {
        return true;
    }
    // 刀k306（css-values-5 §9.3/§9.4）：注册 custom property 值内 random()/
    // random-item() 求值在计算值期替换站——声明支持面以 SENTINEL 哨兵预替换形
    // 裁决（seed 无关判定：min>max 钳制恒定、显式 fixed key 确定；decl_supported
    // 已知属性臂 / validate_decl_value random 臂同口径先例）。替换 None（文法
    // invalid fail-closed）整拒；fixed-echo 保留形（% 叶 §9.3 unresolvable）文法
    // valid 构造性判真——支持性不依赖可解性。插值页 helper
    // `CSS.supports('--number', 'random(300, 100)')` 前置门驱动（random-in-
    // animations 页 24F 直靶——注册表入册后 raw random 形 typed 门拒，门假阳
    // 性仅存在于未注册 fallback 路径）。
    // <https://drafts.csswg.org/css-values-5/#random-evaluating>
    // Some(None)＝替换 fail-closed（文法 invalid）；None＝无 random 词（原文裁决）。
    let rand_sub = if v.as_bytes().windows(6).any(|w| w.eq_ignore_ascii_case(b"random")) {
        Some(zero_css_parser::values::substitute_random_values(
            v,
            prop,
            &zero_css_parser::values::RandomEvalContext::SENTINEL,
        ))
    } else {
        None
    };
    let v_eff: &str = match rand_sub.as_ref() {
        None => v,
        Some(None) => return false,
        Some(Some(std::borrow::Cow::Owned(t))) => {
            let t = t.trim();
            if t.contains("random(") {
                return true;
            }
            t
        }
        Some(Some(std::borrow::Cow::Borrowed(b))) => b,
    };
    if canonicalize_value(&p.syntax, v_eff, RegCtx::with_font(16.0)).is_some() {
        return true;
    }
    if let Some(expr) = zero_css_parser::values::parse_math_function(v_eff) {
        let fam = zero_css_parser::values::calc_expr_math_type(&expr);
        let fam_ok = match &p.syntax {
            SyntaxDescriptor::Universal | SyntaxDescriptor::Normal => true,
            SyntaxDescriptor::Combined(comps) => comps
                .iter()
                .any(|c| c.kind.is_some_and(|k| math_family_accepts(k, fam, v_eff))),
        };
        if fam_ok {
            return true;
        }
    }
    false
}

/// 全注册名 JSON 清单（刀 TD1：computedStyleMap iteration 枚举消费；字典序
/// 输出——HashMap 迭代序不定，确定性供测试比对；双通道合并去重）。
pub(crate) fn names_json() -> String {
    let mut names = RULE_REGISTRY.with(|r| r.borrow().keys().cloned().collect::<std::vec::Vec<String>>());
    names.extend(REGISTRY.with(|r| r.borrow().keys().cloned().collect::<std::vec::Vec<String>>()));
    names.sort_unstable();
    names.dedup();
    let items = names.iter().map(|n| format!("\"{}\"", n)).collect::<Vec<_>>().join(",");
    format!("[{}]", items)
}

/// `<custom-property-name>` 校验：`--` 前缀（dashed-ident 的运行时最小面——语料
/// register-property.html 接受 `--name2, no need for escapes` 带空格/逗号形，
/// 仅拒非 `--` 前缀与空串）。
fn valid_custom_property_name(name: &str) -> bool {
    name.starts_with("--") && name.len() > 2
}

/// ident 字面量 CSS 转义解码（css-syntax-3 §4.3.7 consume an escaped character）：
/// `\` + 1–6 位 hex（后随单个空白一并消费）→ 码点（越界/代理/空 → U+FFFD）；
/// `\` + 非 hex 字面直写；`\` EOF → U+FFFD。解码恒有定义（合法转义形全覆盖），
/// 返回 String 而非 Option——非法性由调用方 [`valid_ident_literal`] 按解码形裁决
///（`banan\61`≡`banana`、`\1F914`→🤔 语料锚定）。
fn decode_css_ident(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        let mut hex = String::new();
        while let Some(&h) = chars.peek() {
            if hex.len() < 6 && h.is_ascii_hexdigit() {
                hex.push(h);
                chars.next();
            } else {
                break;
            }
        }
        if !hex.is_empty() {
            // hex 后随单个空白是转义定界符，一并消费（`<\6c ength>` 类型名臂不
            // 走本函数——ident 字面量通道专属）。
            if matches!(chars.peek(), Some(' ' | '\t' | '\n' | '\r' | '\u{000C}')) {
                chars.next();
            }
            let v = u32::from_str_radix(&hex, 16).unwrap_or(0);
            out.push(char::from_u32(v).filter(|&c| c != '\0').unwrap_or('\u{FFFD}'));
        } else {
            match chars.next() {
                Some(n) => out.push(n),
                None => out.push('\u{FFFD}'),
            }
        }
    }
    out
}

/// ident 字面量校验（§support-syntax custom-ident 字面量：CSS ident 字符集子面——
/// 字母/数字/连字符/下划线 + U+0080 以上直写形（css-syntax-3 §4.3.3 `<ident-start-char>`/
/// `<ident-char>` 非 ASCII 段——`\1F914`→🤔 解码形语料锚定合法），首字符非数字；
/// 禁 CSS 宽关键字与 component-name 同名）。
fn valid_ident_literal(s: &str) -> bool {
    let mut chars = s.chars();
    match chars.next() {
        Some(c) if c.is_ascii_alphabetic() || c == '_' || c == '-' || c as u32 >= 0x80 => {}
        _ => return false,
    }
    if !chars.all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c as u32 >= 0x80) {
        return false;
    }
    // 禁名面（§support-syntax）：CSS 宽关键字 + `default`（ASCII ci——语料
    // INHERIT/unsEt/REVert/deFAUlT 四形锚定）+ component-name 同名。
    // `none` **合法**（语料 `<url> | none` / `<transform-list>|none` 两页 Chrome-green
    // 锚定——tentative 页先行面；首版误禁曾致两页仍死）。
    let lower = s.to_ascii_lowercase();
    !matches!(
        lower.as_str(),
        "inherit" | "initial" | "unset" | "revert" | "revert-layer" | "default"
    ) && !TypeKind::is_component_name(s)
}

/// `<syntax-string>` 文法解析（§support-syntax：`*` / `normal` / `<type>`[+|#]
/// [ `|` `<type>`[+|#] ]*，ident 字面量可作分量；`*` 不可组合；非法返 None）。
/// 文法硬化（register-property-syntax-parsing 语料锚定）：`<…>` 括号内禁空白
/// （`< length>`/`<length >`/`<\6c ength>` 非法——类型名不做转义解码）；
/// 乘子须紧邻分量（`<length> +` 非法）；`<transform-list>` 禁乘子（已自带
/// 列表语义）；ident 字面量做 CSS 转义解码（`banan\61`≡`banana`、`\1F914`
/// 非 ASCII）并按解码形大小写不敏感禁 CSS 宽关键字/component-name 同名
///（`<length>|INHERIT` 非法）。
fn parse_syntax_descriptor(s: &str) -> Option<SyntaxDescriptor> {
    let t = s.trim();
    if t == "*" {
        return Some(SyntaxDescriptor::Universal);
    }
    if t == "normal" {
        return Some(SyntaxDescriptor::Normal);
    }
    if t.is_empty() || t.contains('*') {
        return None;
    }
    let mut components = Vec::new();
    for alt in t.split('|') {
        let alt = alt.trim();
        if alt.is_empty() {
            return None;
        }
        // 乘子须紧邻分量（`<length> +` 语料锚定非法——剥乘子后核心段不得有
        // 尾随空白；`|` 两侧空白由 alt.trim 消化，`<length>+ ` 整体 trim 后合法）。
        let (list, core) = match alt.as_bytes().last() {
            Some(b'+') => {
                let core = &alt[..alt.len() - 1];
                if core.ends_with(char::is_whitespace) {
                    return None;
                }
                (ListMarker::Space, core)
            }
            Some(b'#') => {
                let core = &alt[..alt.len() - 1];
                if core.ends_with(char::is_whitespace) {
                    return None;
                }
                (ListMarker::Comma, core)
            }
            _ => (ListMarker::Single, alt),
        };
        if core.is_empty() {
            return None;
        }
        let comp = if let Some(inner) = core.strip_prefix('<').and_then(|c| c.strip_suffix('>')) {
            // 类型名：括号内禁空白（含转义——类型名不解码，`<\6c ength>` 锚定非法）。
            if inner.is_empty() || inner.chars().any(char::is_whitespace) {
                return None;
            }
            let kind = TypeKind::from_name(inner)?;
            // <transform-list> 已自带列表语义，禁 +/# 乘子。
            if kind == TypeKind::TransformList && list != ListMarker::Single {
                return None;
            }
            SyntaxComponent {
                kind: Some(kind),
                ident: String::new(),
                list,
            }
        } else {
            // ident 字面量：CSS 转义解码后校验（含 ',' 与空白拒——`banana,nya`
            // 锚定）；禁名按解码形大小写不敏感（INHERIT/unsEt/deFAUlt 锚定）。
            let decoded = decode_css_ident(core);
            if decoded.is_empty() || decoded.chars().any(|c| c.is_whitespace() || c == ',') {
                return None;
            }
            if !valid_ident_literal(&decoded) {
                return None;
            }
            SyntaxComponent {
                kind: None,
                ident: decoded,
                list,
            }
        };
        components.push(comp);
    }
    Some(SyntaxDescriptor::Combined(components))
}

/// 计算阶段上下文（canonicalize/initial/替换面消费；注册门 strict face 不消费
/// ——font-relative/视口在注册门恒拒。刀 ATP-R2 计算值通道引入：视口经
/// `computed_style_cache::gcs_viewport_dims` 真值、lh 由调用方自元素 style 取）。
#[derive(Debug, Clone, Copy)]
pub(crate) struct RegCtx {
    /// 元素 font-size px（em/rem 折算基准）。
    pub(crate) font_size_px: f64,
    /// 元素 line-height px（lh 原子折算基准）。
    pub(crate) line_height_px: f64,
    /// 源元素兄弟序 (1 基序, 兄弟总数)——tree-counting 叶求值基准（k240）。
    /// None = 无 DOM 视图通道（注册校验/纯串化消费方）→ 叶求值 None
    /// fail-closed（与 css-parser [`zero_css_parser::values::CalcContext`]
    /// 同口径）。值含 sibling 记号才参与求值，其余零漂移。
    /// <https://drafts.csswg.org/css-values-5/#tree-counting>
    pub(crate) sibling: Option<(u64, u64)>,
}

impl RegCtx {
    /// 仅 font ctx 的缺省形（lh 取 UA 近似 font×1.2——纯字体面调用方/Pin 测）。
    pub(crate) fn with_font(font_size_px: f64) -> Self {
        Self {
            font_size_px,
            line_height_px: font_size_px * 1.2,
            sibling: None,
        }
    }
}

/// 计算阶段裸形 length 原子（非 calc 形）：真视口/lh/em ctx 折算（css-values-4
/// §6 单位基准）。与注册门 [`strict_length_atom`] 分道——名义视口/拒 font-relative
/// 是注册面语义；计算面按元素上下文折算（`13vw`→104px @800×600、`10lh`→200px
/// @line-height:20px 锚定）。绝对族已在 `parse_length` 折 px（`1in`→`LengthValue::Px(96)`）。
fn computed_length_atom(s: &str, ctx: RegCtx, allow_pct: bool) -> Option<CalcAtom> {
    use zero_css_parser::values::LengthValue as L;
    let v = zero_css_parser::values::parse_length(s.trim())?;
    let (vw, vh) = super::computed_style_cache::gcs_viewport_dims();
    Some(match v {
        L::Px(n) => CalcAtom::Len(n),
        L::Percentage(n) if allow_pct => CalcAtom::Pct(n),
        L::Percentage(_) => return None,
        L::Em(n) | L::Rem(n) => CalcAtom::Len(n * ctx.font_size_px),
        L::Lh(n) => CalcAtom::Len(n * ctx.line_height_px),
        // ex/ch 静态度量兜底（同 computed_style calc 通道 ex 0.8/ch 1.0 Ahem 口径）。
        L::Ex(n) => CalcAtom::Len(n * ctx.font_size_px * 0.8),
        L::Ch(n) => CalcAtom::Len(n * ctx.font_size_px),
        L::Vw(n)
        | L::Svw(n)
        | L::Lvw(n)
        | L::Dvw(n)
        | L::Cqw(n)
        | L::Cqi(n)
        | L::Vi(n)
        | L::Svi(n)
        | L::Lvi(n)
        | L::Dvi(n) => CalcAtom::Len(n * vw / 100.0),
        L::Vh(n)
        | L::Svh(n)
        | L::Lvh(n)
        | L::Dvh(n)
        | L::Cqh(n)
        | L::Cqb(n)
        | L::Vb(n)
        | L::Svb(n)
        | L::Lvb(n)
        | L::Dvb(n) => CalcAtom::Len(n * vh / 100.0),
        L::Vmin(n) | L::Svmin(n) | L::Lvmin(n) | L::Dvmin(n) | L::Cqmin(n) => CalcAtom::Len(n * vw.min(vh) / 100.0),
        L::Vmax(n) | L::Svmax(n) | L::Lvmax(n) | L::Dvmax(n) | L::Cqmax(n) => CalcAtom::Len(n * vw.max(vh) / 100.0),
        // FIXME(regprop-lh-rest)：root 族（rex/rcap/rch/ric/rlh）与 cap/ic 计算
        // 阶段折算未接（无 root 字体/字形度量 ctx；corpus 目标面无锚）。
        _ => return None,
    })
}

/// `<integer>` 计算舍入（css-values-4 §C 数值舍入：ties 朝 +∞——2.5→3、-2.5→-2；
/// 修复前 `f64::round` 为 half-away-from-zero，负 ties 面错向）。
/// <https://drafts.csswg.org/css-values-4/#combine-math>
fn round_integer_ties_up(x: f64) -> i64 {
    (x + 0.5).floor() as i64
}

/// 括号深度 0 处按分隔符切分（transform 函数表/参数表——嵌套 calc() 内分隔符
/// 不切）。空输入返 None；切出项保留原文（调用方 trim）。
fn split_top_level(s: &str, sep: u8) -> Option<Vec<&str>> {
    let t = s.trim();
    if t.is_empty() {
        return None;
    }
    let b = t.as_bytes();
    let (mut depth, mut start) = (0usize, 0usize);
    let mut parts = Vec::new();
    for (i, &c) in b.iter().enumerate() {
        match c {
            b'(' => depth += 1,
            b')' => depth = depth.saturating_sub(1),
            _ if depth == 0 && c == sep => {
                parts.push(&t[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    parts.push(&t[start..]);
    Some(parts)
}

/// transform 函数参数族（css-transforms-1 §2 函数参数文法）。
#[derive(Debug, Clone, Copy, PartialEq)]
enum TransformParamKind {
    /// length-percentage 参数（translate/translateX/Y）。
    LenPct,
    /// 纯 length 参数（translateZ/perspective——% 非法面）。
    Length,
    /// number 参数（scale 族/matrix 族/rotate3d 轴）。
    Number,
    /// angle 参数（rotate 族/skew 族）。
    Angle,
}

/// transform 函数名 + 参数序 → 参数族（未知函数返 None = 整函数原文回显）。
fn transform_param_kind(name: &str, idx: usize) -> Option<TransformParamKind> {
    use TransformParamKind::*;
    Some(match name.to_ascii_lowercase().as_str() {
        "translate" | "translate3d" => match idx {
            0 | 1 => LenPct,
            2 => Length,
            _ => return None,
        },
        "translatex" | "translatey" => LenPct,
        "translatez" => Length,
        "scale" | "scale3d" | "scalex" | "scaley" | "scalez" | "matrix" | "matrix3d" => Number,
        "rotate" | "rotatex" | "rotatey" | "rotatez" | "skew" | "skewx" | "skewy" => Angle,
        "rotate3d" if idx <= 2 => Number,
        "rotate3d" if idx == 3 => Angle,
        "perspective" => Length,
        _ => return None,
    })
}

/// transform 值计算串化（刀 ATP-R2）：逐函数逐参数按族路由——需计算参数
/// （calc 形 / font-relative·视口族裸原子）折算重写，其余参数与未知函数整段
/// 原文回显（fail-open——`rotate(42deg)`/`translateX(10%) scale(2)` passthrough
/// 语料零漂移）。函数表按空白深度 0 切分（`matrix(1, 0, …)` 逗号+空白参数安全）。
fn canonicalize_transform_value(v: &str, ctx: RegCtx) -> Option<String> {
    let t = v.trim();
    if t.is_empty() || t.eq_ignore_ascii_case("none") {
        return Some(t.to_string());
    }
    let funcs = split_top_level(t, b' ')?;
    let mut changed = false;
    let mut out = Vec::with_capacity(funcs.len());
    for f in funcs {
        match canonicalize_transform_function(f, ctx) {
            Some(s) => {
                changed = true;
                out.push(s);
            }
            None => out.push(f.trim().to_string()),
        }
    }
    Some(if changed { out.join(" ") } else { t.to_string() })
}

/// 单函数参数级串化：任一参数不可解析/无参数需重写 → None（调用方回退原文）。
fn canonicalize_transform_function(f: &str, ctx: RegCtx) -> Option<String> {
    let open = f.find('(')?;
    if !f.ends_with(')') {
        return None;
    }
    let name = f[..open].trim();
    if name.is_empty() {
        return None;
    }
    let args_raw = &f[open + 1..f.len() - 1];
    let args = split_top_level(args_raw, b',')?;
    let mut rewritten = false;
    let mut parts = Vec::with_capacity(args.len());
    for (idx, a) in args.iter().enumerate() {
        let t = a.trim();
        let kind = transform_param_kind(name, idx)?;
        match rewrite_transform_arg(t, kind, ctx)? {
            s if s == t => parts.push(t.to_string()),
            s => {
                rewritten = true;
                parts.push(s);
            }
        }
    }
    if !rewritten {
        return None;
    }
    Some(format!("{}({})", name, parts.join(", ")))
}

/// 单参数按族串化：calc 形按族分道（number/angle → 注册门求值器标量；
/// lp/length → computed 通道 canonical）；font-relative/视口族裸原子经
/// [`computed_length_atom`] 折算；其余裸 token 原样。参数族不合 → None。
fn rewrite_transform_arg(t: &str, kind: TransformParamKind, ctx: RegCtx) -> Option<String> {
    use TransformParamKind::*;
    match kind {
        Number => {
            if let Some(CalcAtom::Num(n)) = calc_eval_strict(t, ctx.sibling) {
                return Some(super::computed_style::format_num(n, ""));
            }
            if calc_eval_strict(t, ctx.sibling).is_some() {
                return None; // calc 形但非 number 族 → 参数非法
            }
        }
        Angle => {
            if let Some(CalcAtom::Angle(d)) = calc_eval_strict(t, ctx.sibling) {
                return Some(super::computed_style::format_num(d, "deg"));
            }
            if calc_eval_strict(t, ctx.sibling).is_some() {
                return None;
            }
        }
        LenPct | Length => {
            if let Some(expr) = zero_css_parser::values::parse_calc(t) {
                return super::computed_style::calc_computed_to_css(&expr, ctx.font_size_px, ctx.sibling);
            }
            if token_needs_length_compute(t) {
                let a = computed_length_atom(t, ctx, kind == LenPct)?;
                return Some(match a {
                    CalcAtom::Len(n) => super::computed_style::format_num(n, "px"),
                    CalcAtom::Pct(n) => super::computed_style::format_num(n, "%"),
                    _ => return None,
                });
            }
        }
    }
    Some(t.to_string())
}

/// 裸 token 是否 font-relative/视口族（计算必涉——非绝对/`%` 形即需折算）。
fn token_needs_length_compute(t: &str) -> bool {
    use zero_css_parser::values::LengthValue as L;
    matches!(
        zero_css_parser::values::parse_length(t),
        Some(L::Em(_))
            | Some(L::Ex(_))
            | Some(L::Rem(_))
            | Some(L::Ch(_))
            | Some(L::Lh(_))
            | Some(L::Vw(_))
            | Some(L::Vh(_))
            | Some(L::Vmin(_))
            | Some(L::Vmax(_))
            | Some(L::Svw(_))
            | Some(L::Svh(_))
            | Some(L::Svmin(_))
            | Some(L::Svmax(_))
            | Some(L::Lvw(_))
            | Some(L::Lvh(_))
            | Some(L::Lvmin(_))
            | Some(L::Lvmax(_))
            | Some(L::Dvw(_))
            | Some(L::Dvh(_))
            | Some(L::Dvmin(_))
            | Some(L::Dvmax(_))
            | Some(L::Cqw(_))
            | Some(L::Cqh(_))
            | Some(L::Cqi(_))
            | Some(L::Cqb(_))
            | Some(L::Cqmin(_))
            | Some(L::Cqmax(_))
            | Some(L::Vi(_))
            | Some(L::Vb(_))
            | Some(L::Svi(_))
            | Some(L::Svb(_))
            | Some(L::Lvi(_))
            | Some(L::Lvb(_))
            | Some(L::Dvi(_))
            | Some(L::Dvb(_))
    )
}

/// 按分量类型串化单值（canonical 计算形；不可解析返 None = guaranteed-invalid 面）。
fn canonicalize_scalar(kind: TypeKind, value: &str, ctx: RegCtx) -> Option<String> {
    let v = value.trim();
    match kind {
        TypeKind::Angle => {
            // calc 路由先行（刀 ATP-R2——`calc(360deg + 400grad)`→`720deg`），
            // 注册门求值器角度原子族自检（非 angle 族 calc → None）；退化裸形。
            if let Some(CalcAtom::Angle(d)) = calc_eval_strict(v, ctx.sibling) {
                return Some(super::computed_style::format_num(d, "deg"));
            }
            // k264：css-parser 数学通道兜底——注册门求值器拒 font-relative 原子
            //（em/rem 属注册 initial-value 面语义），计算通道 font-relative 折
            // ctx font（rem=ctx.font_size_px 基，css-values-4 §6）；sign() 族乘积
            // 形同通道（`calc(sign(20rem - 20px) * 180deg)` WPT variables-
            // animation 端点锚定）。族判/单位记号门见 fold_math_endpoint。
            if let Some(s) = fold_math_endpoint(TypeKind::Angle, v) {
                return Some(s);
            }
            let deg = parse_angle(v)?;
            Some(super::computed_style::format_num(deg, "deg"))
        }
        TypeKind::Time => {
            if let Some(CalcAtom::Time(s)) = calc_eval_strict(v, ctx.sibling) {
                return Some(super::computed_style::format_num(s, "s"));
            }
            let s = parse_time(v)?;
            Some(super::computed_style::format_num(s, "s"))
        }
        TypeKind::Resolution => {
            if let Some(CalcAtom::Res(dppx)) = calc_eval_strict(v, ctx.sibling) {
                return Some(super::computed_style::format_num(dppx, "dppx"));
            }
            let dppx = parse_resolution(v)?;
            Some(super::computed_style::format_num(dppx, "dppx"))
        }
        TypeKind::Number => {
            if let Some(CalcAtom::Num(n)) = calc_eval_strict(v, ctx.sibling) {
                return Some(super::computed_style::format_num(n, ""));
            }
            Some(super::computed_style::format_num(v.parse::<f64>().ok()?, ""))
        }
        TypeKind::Integer => {
            if let Some(CalcAtom::Num(n)) = calc_eval_strict(v, ctx.sibling) {
                return Some(format!("{}", round_integer_ties_up(n)));
            }
            Some(format!("{}", round_integer_ties_up(v.parse::<f64>().ok()?)))
        }
        TypeKind::Percentage => {
            if let Some(CalcAtom::Pct(n)) = calc_eval_strict(v, ctx.sibling) {
                return Some(super::computed_style::format_num(n, "%"));
            }
            let n = v.strip_suffix('%')?.trim().parse::<f64>().ok()?;
            Some(super::computed_style::format_num(n, "%"))
        }
        TypeKind::Length | TypeKind::LengthPercentage => {
            // calc 形：共享 computed 通道（computed_style `calc_computed_to_css`——
            // css-values-4 §10.11 canonical 口径 + 真视口/font ctx；ref 元素
            // min-height gCS 同机产出，期望值同源。刀 ATP-R2：修复前注册门
            // 求值器拒 em 原子/按名义视口折算 → 空串/错值，registered-property-
            // computation `calc(19em - 2%)`→`calc(-2% + 190px)` 全形锚定）。
            if let Some(expr) = zero_css_parser::values::parse_calc(v) {
                // k240：sibling ctx 穿线（len+% 混合式叶在 computed 通道折算——
                // `calc((sibling-index() * 8px) + (sibling-count() * 5%))`→
                // `calc(15% + 24px)` 锚定）。
                return super::computed_style::calc_computed_to_css(&expr, ctx.font_size_px, ctx.sibling);
            }
            // 裸形：真视口/lh ctx 折算（`13vw`→104px、`10lh`→200px 锚定）。
            let allow_pct = kind == TypeKind::LengthPercentage;
            let a = computed_length_atom(v, ctx, allow_pct)?;
            match a {
                CalcAtom::Len(n) => Some(super::computed_style::format_num(n, "px")),
                CalcAtom::Pct(n) => Some(super::computed_style::format_num(n, "%")),
                _ => None,
            }
        }
        TypeKind::Color => {
            // k240：通道内 tree-counting 叶预折（`color(srgb 0 calc(0.2 * sibling-index()) 0)`
            // ——parse_color 无 calc 通道；span 折字面量后再入色面）。
            let resolved = if v.contains("sibling-") {
                super::tree_counting::resolve_tree_counting_str(v, ctx.sibling)
            } else {
                None
            };
            let v = resolved.as_deref().unwrap_or(v);
            // css-parser 全色面（命名色 green→rgb(0,128,0) 锚定）→ rgb/rgba
            // canonical（computed_style::color_to_css 同形，alpha 最短十进制）。
            let cv = zero_css_parser::values::parse_color(v)?;
            let c = crate::paint::color_value_to_render(&cv);
            if c.a == 255 {
                Some(format!("rgb({}, {}, {})", c.r, c.g, c.b))
            } else {
                Some(format!(
                    "rgba({}, {}, {}, {})",
                    c.r,
                    c.g,
                    c.b,
                    super::canvas::serialize_alpha(c.a)
                ))
            }
        }
        TypeKind::TransformList | TypeKind::TransformFunction => {
            // 参数级计算串化（刀 ATP-R2——`translateX(10em)`→`translateX(100px)`、
            // `scale(calc(2 + 2))`→`scale(4)`；css-properties-values-api-1
            // §computation-of-computed-values transform 参数面）。
            canonicalize_transform_value(v, ctx)
        }
        // ident/url()/image 函数形：计算串化取原文（注册门裁决文法——
        // 语料 `url(a)`/`linear-gradient(...)`/`light-dark(...)` 原样回显）。
        TypeKind::CustomIdent | TypeKind::UrlKind | TypeKind::ImageKind => Some(v.to_string()),
        // 引号串：解码 token 后双引号重串化（同 strict_scalar StringKind 臂注）。
        TypeKind::StringKind => match zero_css_parser::Tokenizer::new(v).collect_tokens().first() {
            Some(zero_css_parser::Token::String(s)) => {
                Some(format!("\"{}\"", zero_css_parser::tokenizer::escape_css_string(s)))
            }
            _ => Some(v.to_string()),
        },
    }
}

/// `123deg` → 123.0（deg canonical；grad/rad/turn 换算；单位 ci——css 单位
/// ascii 大小写不敏感，`3dPpX` 同口径）。
fn parse_angle(s: &str) -> Option<f64> {
    let (num, unit) = split_num_unit(s)?;
    angle_unit_to_deg(num, &unit.to_ascii_lowercase())
}

/// time 端点解析（s canonical；单位 ci）。
fn parse_time(s: &str) -> Option<f64> {
    let (num, unit) = split_num_unit(s)?;
    time_unit_to_sec(num, &unit.to_ascii_lowercase())
}

/// resolution 端点解析（dppx canonical；1dppx=96dpi、1dpcm=2.54dpi；单位 ci；
/// 负值恒拒——css-values-4 §6.4「allowed range of <resolution> values always
/// excludes negative values」，register-property-syntax-parsing `-5.3dpcm` 锚定）。
fn parse_resolution(s: &str) -> Option<f64> {
    let (num, unit) = split_num_unit(s)?;
    resolution_unit_to_dppx(num, &unit.to_ascii_lowercase())
}

/// `123deg` → (123.0, "deg") 形拆分。
fn split_num_unit(v: &str) -> Option<(f64, &str)> {
    let idx = v.find(|c: char| c.is_ascii_alphabetic())?;
    let (num, unit) = v.split_at(idx);
    Some((num.trim().parse::<f64>().ok()?, unit))
}

/// length-percentage 端点解析 → (数值, "px"|"%)（em/rem 按元素 font-size 解析 px）。
fn parse_lp(s: &str, font_size_px: f64) -> Option<(f64, &'static str)> {
    match zero_css_parser::values::parse_length(s.trim())? {
        zero_css_parser::values::LengthValue::Px(n) => Some((n, "px")),
        zero_css_parser::values::LengthValue::Percentage(n) => Some((n, "%")),
        zero_css_parser::values::LengthValue::Em(n) | zero_css_parser::values::LengthValue::Rem(n) => {
            Some((n * font_size_px, "px"))
        }
        _ => None,
    }
}

// ===================== 注册门 strict face（刀 RP1，2026-11-18） =====================
// 与 lenient 计算面（canonicalize_*/parse_lp：em→px 求值消费）分离——注册门按
// register-property-syntax-parsing 语料硬裁：font-relative 长度拒、纯 <length>
// 拒 %、calc 分型校验、<declaration-value> 坏 token 面（bad-string/bad-url/
// 顶层 `;`/顶层 `!`/var()）、CSS 宽关键字值禁、<string>/<url>/<image>/
// <transform-function> 值形门、整数 token 文法（`1.0`/`1e0` 拒）。

/// 注册门名义视口（视口/容器族原子折 px 用——注册时无视口上下文）。
/// FIXME(regprop-vp)：initial 含视口族时 gCS 兜底按名义视口显示，计算链
/// （style-system 视口上下文）接管后替换。
const REGISTER_NOMINAL_VIEWPORT: (f64, f64) = (1280.0, 800.0);

/// 注册门 calc 原子族（css-values-4 §10.5 型别子面）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum CalcAtom {
    /// 无单位数。
    Num(f64),
    /// 绝对/视口/容器长度（已折 px）。
    Len(f64),
    /// 百分比（% 前数值）。
    Pct(f64),
    /// len+% 混合形（px 部, % 部）。
    MixedLenPct(f64, f64),
    /// 角度（折 deg）。
    Angle(f64),
    /// 时间（折 s）。
    Time(f64),
    /// 分辨率（折 dppx）。
    Res(f64),
}

/// 角度原子单位折 deg（ci——css 单位 ascii 大小写不敏感）。
fn angle_unit_to_deg(n: f64, unit: &str) -> Option<f64> {
    match unit {
        "deg" => Some(n),
        "grad" => Some(n * 360.0 / 400.0),
        "rad" => Some(n * 180.0 / std::f64::consts::PI),
        "turn" => Some(n * 360.0),
        _ => None,
    }
}

/// time 原子单位折 s。
fn time_unit_to_sec(n: f64, unit: &str) -> Option<f64> {
    match unit {
        "s" => Some(n),
        "ms" => Some(n / 1000.0),
        _ => None,
    }
}

/// 分辨率原子单位折 dppx（1dppx=96dpi、1dpcm=2.54dpi；负值恒拒）。
fn resolution_unit_to_dppx(n: f64, unit: &str) -> Option<f64> {
    let v = match unit {
        "dppx" | "x" => n,
        "dpi" => n / 96.0,
        "dpcm" => n * 2.54 / 96.0,
        _ => return None,
    };
    (v >= 0.0).then_some(v)
}

/// calc 原子长度单位折 px（绝对族 + 视口/容器族名义视口；font-relative 族与
/// 未知单位拒——`calc(4px + 3em)` 语料锚定非法）。
fn length_unit_to_px(n: f64, unit: &str) -> Option<f64> {
    let (w, h) = REGISTER_NOMINAL_VIEWPORT;
    Some(match unit {
        "px" => n,
        "cm" => n * 96.0 / 2.54,
        "mm" => n * 96.0 / 25.4,
        "q" => n * 96.0 / 254.0,
        "in" => n * 96.0,
        "pt" => n * 96.0 / 72.0,
        "pc" => n * 16.0,
        "vw" | "svw" | "lvw" | "dvw" | "cqw" | "cqi" | "vi" | "svi" | "lvi" | "dvi" => n * w / 100.0,
        "vh" | "svh" | "lvh" | "dvh" | "cqh" | "cqb" | "vb" | "svb" | "lvb" | "dvb" => n * h / 100.0,
        "vmin" | "svmin" | "lvmin" | "dvmin" | "cqmin" => n * w.min(h) / 100.0,
        "vmax" | "svmax" | "lvmax" | "dvmax" | "cqmax" => n * w.max(h) / 100.0,
        _ => return None,
    })
}

/// ± 分型算术（css-values-4 §10.1：同族相加减；len↔% 混合归 [`CalcAtom::MixedLenPct`]）。
fn calc_add_sub(a: CalcAtom, b: CalcAtom, add: bool) -> Option<CalcAtom> {
    let s = |x: f64, y: f64| if add { x + y } else { x - y };
    use CalcAtom::*;
    Some(match (a, b) {
        (Num(x), Num(y)) => Num(s(x, y)),
        (Len(x), Len(y)) => Len(s(x, y)),
        (Pct(x), Pct(y)) => Pct(s(x, y)),
        (Angle(x), Angle(y)) => Angle(s(x, y)),
        (Time(x), Time(y)) => Time(s(x, y)),
        (Res(x), Res(y)) => Res(s(x, y)),
        (Len(x), Pct(y)) => MixedLenPct(x, if add { y } else { -y }),
        (Pct(x), Len(y)) => MixedLenPct(if add { y } else { -y }, x),
        (MixedLenPct(px, pc), Len(y)) => MixedLenPct(if add { px + y } else { px - y }, pc),
        (Len(y), MixedLenPct(px, pc)) => MixedLenPct(if add { px + y } else { y - px }, pc),
        (MixedLenPct(px, pc), Pct(y)) => MixedLenPct(px, if add { pc + y } else { pc - y }),
        (Pct(y), MixedLenPct(px, pc)) => MixedLenPct(if add { px } else { -px }, if add { pc + y } else { y - pc }),
        (MixedLenPct(px, pc), MixedLenPct(qx, qc)) => {
            MixedLenPct(if add { px + qx } else { px - qx }, if add { pc + qc } else { pc - qc })
        }
        _ => return None,
    })
}

/// 原子标量缩放（乘除共用；`<t> * <number>` / `<t> / <number>`）。
fn calc_scale(a: CalcAtom, k: f64) -> CalcAtom {
    match a {
        CalcAtom::Num(x) => CalcAtom::Num(x * k),
        CalcAtom::Len(x) => CalcAtom::Len(x * k),
        CalcAtom::Pct(x) => CalcAtom::Pct(x * k),
        CalcAtom::MixedLenPct(x, y) => CalcAtom::MixedLenPct(x * k, y * k),
        CalcAtom::Angle(x) => CalcAtom::Angle(x * k),
        CalcAtom::Time(x) => CalcAtom::Time(x * k),
        CalcAtom::Res(x) => CalcAtom::Res(x * k),
    }
}

/// ×÷ 分型算术（css-values-4 §10.1：乘除单侧标量；除数须标量）。
fn calc_mul_div(a: CalcAtom, b: CalcAtom, mul: bool) -> Option<CalcAtom> {
    if let (CalcAtom::Num(x), CalcAtom::Num(y)) = (a, b) {
        return Some(CalcAtom::Num(if mul { x * y } else { x / y }));
    }
    if mul {
        match (a, b) {
            (CalcAtom::Num(x), other) => Some(calc_scale(other, x)),
            (other, CalcAtom::Num(y)) => Some(calc_scale(other, y)),
            _ => None,
        }
    } else {
        match (a, b) {
            (other, CalcAtom::Num(y)) => Some(calc_scale(other, 1.0 / y)),
            _ => None,
        }
    }
}

/// 注册门 calc 解析求值器（css-values-4 §10 最小子面）：数字+单位原子
///（font-relative 原子即拒）、%/角度/时间/分辨率、`+ - * /` 分型算术、
/// 括号与嵌套 calc()、sign()/abs() 叶、`var(` 即拒。min()/max()/clamp()
/// 未接（FIXME(regprop-calc-fns)：注册门罕见形，语料面未覆盖）。
struct RegisterCalcParser<'a> {
    b: &'a [u8],
    i: usize,
    /// tree-counting 叶求值基准（k240；None = 无 DOM 视图 fail-closed）。
    sibling: Option<(u64, u64)>,
}

impl<'a> RegisterCalcParser<'a> {
    fn skip_ws(&mut self) {
        while self.i < self.b.len() && (self.b[self.i] as char).is_whitespace() {
            self.i += 1;
        }
    }

    /// expr := term (('+'|'-') term)*。css-values-4 §10.2 要求 `+`/`-` 两侧空白，
    /// 此处放宽为紧邻也可（`2px*4 + 10px` 语料锚定合法面；无空白的 `1px -2px`
    /// 形语料无锚，FIXME(regprop-calc-ws)：如需严格可在 term 返回时保留空白游标）。
    fn parse_expr(&mut self) -> Option<CalcAtom> {
        let mut acc = self.parse_term()?;
        loop {
            self.skip_ws();
            let op = match self.b.get(self.i) {
                Some(b'+') | Some(b'-') => self.b[self.i],
                _ => return Some(acc),
            };
            self.i += 1;
            let rhs = self.parse_term()?;
            acc = calc_add_sub(acc, rhs, op == b'+')?;
        }
    }

    /// term := factor (('*'|'/') factor)*
    fn parse_term(&mut self) -> Option<CalcAtom> {
        let mut acc = self.parse_factor()?;
        loop {
            self.skip_ws();
            let op = match self.b.get(self.i) {
                Some(b'*') => b'*',
                Some(b'/') => b'/',
                _ => return Some(acc),
            };
            self.i += 1;
            let rhs = self.parse_factor()?;
            acc = calc_mul_div(acc, rhs, op == b'*')?;
        }
    }

    /// factor := ('-'|'+')? primary
    fn parse_factor(&mut self) -> Option<CalcAtom> {
        self.skip_ws();
        match self.b.get(self.i) {
            Some(b'-') => {
                self.i += 1;
                Some(calc_scale(self.parse_factor()?, -1.0))
            }
            Some(b'+') => {
                self.i += 1;
                self.parse_factor()
            }
            _ => self.parse_primary(),
        }
    }

    /// primary := '(' expr ')' | calc( expr ) | 数字原子
    fn parse_primary(&mut self) -> Option<CalcAtom> {
        self.skip_ws();
        match self.b.get(self.i) {
            Some(b'(') => {
                self.i += 1;
                let a = self.parse_expr()?;
                self.skip_ws();
                if self.b.get(self.i) != Some(&b')') {
                    return None;
                }
                self.i += 1;
                Some(a)
            }
            Some(&c) if c == b'c' || c == b'C' => {
                // calc( 嵌套（ci）；var( 注册门即拒；其余函数未接。
                let rest = &self.b[self.i..];
                if rest.len() >= 5 && rest[..4].to_ascii_lowercase().starts_with(b"calc") && rest[4] == b'(' {
                    self.i += 5;
                    let a = self.parse_expr()?;
                    self.skip_ws();
                    if self.b.get(self.i) != Some(&b')') {
                        return None;
                    }
                    self.i += 1;
                    Some(a)
                } else {
                    None
                }
            }
            Some(&c) if c.is_ascii_digit() || c == b'.' => self.parse_number_atom(),
            Some(&c) if c == b's' || c == b'S' => {
                // k240：tree-counting 叶（css-values-5 §tree-counting）——元素
                // 兄弟序/总数作 number 原子进树（`calc(2s * sibling-index())`）。
                // ctx.sibling 不在场（注册校验/纯串化通道无 DOM 视图）→ None
                // fail-closed（与 css-parser CalcContext 叶求值同口径）。
                let rest = &self.b[self.i..];
                // k264：sign() 叶（css-values-4 §10.10 sign-funcs——结果恒
                // <number>，实参任意型别取原子数值符号；Pct/MixedLenPct 无
                // 基线 fail-closed）。注册 initial-value 严格验证面扩函数族
                //（register-property-sign-mixed-lengths 语料锚定
                // `calc(15px + (sign(100vh - 10px) * 5px))` 形）。
                // <https://drafts.csswg.org/css-values-4/#sign-funcs>
                if starts_with_ci(rest, b"sign(") {
                    self.i += 5;
                    let a = self.parse_expr()?;
                    self.skip_ws();
                    if self.b.get(self.i) != Some(&b')') {
                        return None;
                    }
                    self.i += 1;
                    return Some(CalcAtom::Num(match a {
                        CalcAtom::Num(v)
                        | CalcAtom::Len(v)
                        | CalcAtom::Angle(v)
                        | CalcAtom::Time(v)
                        | CalcAtom::Res(v) => {
                            if v > 0.0 {
                                1.0
                            } else if v < 0.0 {
                                -1.0
                            } else {
                                0.0
                            }
                        }
                        CalcAtom::Pct(_) | CalcAtom::MixedLenPct(..) => return None,
                    }));
                }
                let (name, val) = if starts_with_ci(rest, b"sibling-index") {
                    ("sibling-index", self.sibling?.0)
                } else if starts_with_ci(rest, b"sibling-count") {
                    ("sibling-count", self.sibling?.1)
                } else {
                    return None;
                };
                self.i += name.len();
                self.skip_ws();
                if self.b.get(self.i) != Some(&b'(') {
                    return None;
                }
                self.i += 1;
                self.skip_ws();
                if self.b.get(self.i) != Some(&b')') {
                    return None;
                }
                self.i += 1;
                Some(CalcAtom::Num(val as f64))
            }
            Some(&c) if c == b'a' || c == b'A' => {
                // k264：abs() 叶（css-values-4 §10.10——结果随同族实参，家族
                // 保持取数值绝对值；Pct/MixedLenPct 同 sign 口径 fail-closed
                // ——% 基线不在注册门子面，混合形绝对值不可分量直拆）。
                // <https://drafts.csswg.org/css-values-4/#sign-funcs>
                let rest = &self.b[self.i..];
                if !starts_with_ci(rest, b"abs(") {
                    return None;
                }
                self.i += 4;
                let a = self.parse_expr()?;
                self.skip_ws();
                if self.b.get(self.i) != Some(&b')') {
                    return None;
                }
                self.i += 1;
                Some(match a {
                    CalcAtom::Num(v) => CalcAtom::Num(v.abs()),
                    CalcAtom::Len(v) => CalcAtom::Len(v.abs()),
                    CalcAtom::Angle(v) => CalcAtom::Angle(v.abs()),
                    CalcAtom::Time(v) => CalcAtom::Time(v.abs()),
                    CalcAtom::Res(v) => CalcAtom::Res(v.abs()),
                    CalcAtom::Pct(_) | CalcAtom::MixedLenPct(..) => return None,
                })
            }
            _ => None,
        }
    }

    /// 数字原子：css 数字文法（含指数）+ 可选单位段（ci alpha run / `%`）。
    fn parse_number_atom(&mut self) -> Option<CalcAtom> {
        let start = self.i;
        let mut digits = 0usize;
        while matches!(self.b.get(self.i), Some(c) if c.is_ascii_digit()) {
            self.i += 1;
            digits += 1;
        }
        if self.b.get(self.i) == Some(&b'.') {
            self.i += 1;
            while matches!(self.b.get(self.i), Some(c) if c.is_ascii_digit()) {
                self.i += 1;
                digits += 1;
            }
        }
        if digits == 0 {
            return None;
        }
        // 指数段（`e` 后须有数字，否则回退交单位段——`2e` 非法 css 数字）。
        if matches!(self.b.get(self.i), Some(b'e' | b'E')) {
            let save = self.i;
            self.i += 1;
            if matches!(self.b.get(self.i), Some(b'+' | b'-')) {
                self.i += 1;
            }
            let mut ed = 0usize;
            while matches!(self.b.get(self.i), Some(c) if c.is_ascii_digit()) {
                self.i += 1;
                ed += 1;
            }
            if ed == 0 {
                self.i = save;
            }
        }
        let num: f64 = std::str::from_utf8(&self.b[start..self.i]).ok()?.parse().ok()?;
        let ustart = self.i;
        while matches!(self.b.get(self.i), Some(c) if c.is_ascii_alphabetic()) {
            self.i += 1;
        }
        let unit = std::str::from_utf8(&self.b[ustart..self.i]).ok()?.to_ascii_lowercase();
        // `%` 单字单位（非 alpha——alpha 单位段后独立判定）。
        if unit.is_empty() && self.b.get(self.i) == Some(&b'%') {
            self.i += 1;
            return Some(CalcAtom::Pct(num));
        }
        Some(if unit.is_empty() {
            CalcAtom::Num(num)
        } else if unit == "%" {
            CalcAtom::Pct(num)
        } else if let Some(a) = angle_unit_to_deg(num, &unit) {
            CalcAtom::Angle(a)
        } else if let Some(t) = time_unit_to_sec(num, &unit) {
            CalcAtom::Time(t)
        } else if let Some(r) = resolution_unit_to_dppx(num, &unit) {
            CalcAtom::Res(r)
        } else {
            CalcAtom::Len(length_unit_to_px(num, &unit)?)
        })
    }
}

/// 注册门 calc() 分型求值入口：整值须 `calc( … )` 单函数形（ci 前缀、尾 `)`），
/// 表达式须整段消费。`calc(1px) junk` 残余 → None。k240：裸 tree-counting 形
/// 全值预臂（`--number: sibling-index()` 非 calc 包裹形）+ 叶求值 ctx。
pub(crate) fn calc_eval_strict(value: &str, sibling: Option<(u64, u64)>) -> Option<CalcAtom> {
    let t = value.trim();
    // 裸 tree-counting 形（number 原子出槽按 TypeKind 分型自检——time 槽收
    // Num 原子不匹配回落 plain parse 恒拒，与 spec 型别一致）。
    if let Some(v) = bare_tree_counting_value(t, sibling) {
        return Some(CalcAtom::Num(v as f64));
    }
    let b = t.as_bytes();
    if !(b.len() >= 6 && b[..4].to_ascii_lowercase().as_slice() == b"calc" && b[4] == b'(' && b[b.len() - 1] == b')') {
        return None;
    }
    let mut p = RegisterCalcParser {
        b: &b[5..b.len() - 1],
        i: 0,
        sibling,
    };
    let a = p.parse_expr()?;
    p.skip_ws();
    if p.i != p.b.len() {
        return None;
    }
    Some(a)
}

/// 裸 `sibling-index()` / `sibling-count()` 全值形取值（ci；无 ctx None）。
fn bare_tree_counting_value(t: &str, sibling: Option<(u64, u64)>) -> Option<u64> {
    let (ord, cnt) = sibling?;
    if t.eq_ignore_ascii_case("sibling-index()") {
        return Some(ord);
    }
    if t.eq_ignore_ascii_case("sibling-count()") {
        return Some(cnt);
    }
    None
}

/// ASCII ci 前缀匹配（解析器叶识别辅助——css 单位/函数名 ascii 大小写不敏感）。
fn starts_with_ci(hay: &[u8], needle: &[u8]) -> bool {
    hay.len() >= needle.len() && hay[..needle.len()].eq_ignore_ascii_case(needle)
}

/// 注册门 length 原子（raw 非 calc 形）：parse_length 全文法 + font-relative
/// 族拒 + % 仅 length-percentage 放行（`10%` for `<length>` 拒、`0`/`10vmin` 收）
/// + 视口/容器族名义视口折 px。
fn strict_length_atom(s: &str, allow_percent: bool) -> Option<CalcAtom> {
    use zero_css_parser::values::LengthValue as L;
    let v = zero_css_parser::values::parse_length(s.trim())?;
    Some(match v {
        L::Px(n) => CalcAtom::Len(n),
        L::Percentage(n) if allow_percent => CalcAtom::Pct(n),
        L::Percentage(_) => return None,
        // font-relative 族（css-values-4 §6.2）：注册门拒——初始值须与元素
        // 字体上下文无关（`10em`/`calc(2ex + 16px)`/`calc(4px + 3em)` 语料锚定）。
        L::Em(_)
        | L::Ex(_)
        | L::Rex(_)
        | L::Cap(_)
        | L::Rcap(_)
        | L::Rem(_)
        | L::Ch(_)
        | L::Rch(_)
        | L::Ic(_)
        | L::Ric(_)
        | L::Lh(_)
        | L::Rlh(_) => return None,
        other => CalcAtom::Len(viewport_length_to_px(other)?),
    })
}

/// raw LengthValue 视口/容器族折 px（名义视口；非视口族 None）。
fn viewport_length_to_px(v: zero_css_parser::values::LengthValue) -> Option<f64> {
    use zero_css_parser::values::LengthValue as L;
    let (w, h) = REGISTER_NOMINAL_VIEWPORT;
    Some(match v {
        L::Vw(n)
        | L::Svw(n)
        | L::Lvw(n)
        | L::Dvw(n)
        | L::Cqw(n)
        | L::Cqi(n)
        | L::Vi(n)
        | L::Svi(n)
        | L::Lvi(n)
        | L::Dvi(n) => n * w / 100.0,
        L::Vh(n)
        | L::Svh(n)
        | L::Lvh(n)
        | L::Dvh(n)
        | L::Cqh(n)
        | L::Cqb(n)
        | L::Vb(n)
        | L::Svb(n)
        | L::Lvb(n)
        | L::Dvb(n) => n * h / 100.0,
        L::Vmin(n) | L::Svmin(n) | L::Lvmin(n) | L::Dvmin(n) | L::Cqmin(n) => n * w.min(h) / 100.0,
        L::Vmax(n) | L::Svmax(n) | L::Lvmax(n) | L::Dvmax(n) | L::Cqmax(n) => n * w.max(h) / 100.0,
        _ => return None,
    })
}

/// css-syntax-3 §4.3.10 数字 token 文法（`1.0`/`1e0` 非整数、`2.3e4`/`.5` 合法）。
fn valid_number_token(s: &str) -> bool {
    let t = s.trim();
    let mut chars = t.chars().peekable();
    // 数 token 号符（`-109` 语料锚定；与 valid_integer_token 同形）。
    if matches!(chars.peek(), Some('+' | '-')) {
        chars.next();
    }
    let mut digits = 0usize;
    while matches!(chars.peek(), Some(c) if c.is_ascii_digit()) {
        chars.next();
        digits += 1;
    }
    if chars.peek() == Some(&'.') {
        chars.next();
        while matches!(chars.peek(), Some(c) if c.is_ascii_digit()) {
            chars.next();
            digits += 1;
        }
    }
    if digits == 0 {
        return false;
    }
    if matches!(chars.peek(), Some('e' | 'E')) {
        chars.next();
        if matches!(chars.peek(), Some('+' | '-')) {
            chars.next();
        }
        let mut ed = 0usize;
        while matches!(chars.peek(), Some(c) if c.is_ascii_digit()) {
            chars.next();
            ed += 1;
        }
        if ed == 0 {
            return false;
        }
    }
    chars.peek().is_none()
}

/// css-syntax-3 §4.3.11 整数 token 文法（仅符号+数字——`1.0`/`1e0` 拒锚定）。
fn valid_integer_token(s: &str) -> bool {
    let t = s.trim();
    let mut chars = t.chars().peekable();
    if matches!(chars.peek(), Some('+' | '-')) {
        chars.next();
    }
    let mut digits = 0usize;
    while matches!(chars.peek(), Some(c) if c.is_ascii_digit()) {
        chars.next();
        digits += 1;
    }
    digits > 0 && chars.peek().is_none()
}

/// CSS 宽关键字五枚（值面 ci 禁用；`default` 仅 <custom-ident> 值面追加——
/// `*`/`default` 合法 + `<custom-ident>`/`default` 非法语料双锚）。
fn css_wide_keyword_value(s: &str) -> bool {
    matches!(
        s.to_ascii_lowercase().as_str(),
        "initial" | "inherit" | "unset" | "revert" | "revert-layer"
    )
}

/// <custom-ident> 值面（css-values-4 §4.2.1）：转义解码后 ident 字符集 + CSS
/// 宽关键字与 `default` ci 禁（`foo initial bar` 逐项锚定）。
fn valid_custom_ident_value(s: &str) -> bool {
    let decoded = decode_css_ident(s.trim());
    if decoded.is_empty() {
        return false;
    }
    let mut chars = decoded.chars();
    match chars.next() {
        Some(c) if c.is_ascii_alphabetic() || c == '_' || c == '-' || c as u32 >= 0x80 => {}
        _ => return false,
    }
    if !chars.all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c as u32 >= 0x80) {
        return false;
    }
    !(css_wide_keyword_value(&decoded) || decoded.eq_ignore_ascii_case("default"))
}

/// <string> 值面：整值恰为一个字符串 token（css-syntax-3 §4.3.2/§4.3.4）——
/// 首非引号拒；串后残余 token 拒（`"foo" bar` 锚定）；EOF 未闭合合法
///（`'foo bar` 锚定）；串内裸换行 bad（`"\n` 锚定）。
fn valid_string_token(s: &str) -> bool {
    let t = s.trim();
    let b = t.as_bytes();
    if b.is_empty() || (b[0] != b'"' && b[0] != b'\'') {
        return false;
    }
    let mut i = 0usize;
    if !scan_string_token(b, &mut i) {
        return false;
    }
    b[i..].iter().all(|&c| (c as char).is_whitespace())
}

/// <url> 值面（css-values-4 §3.3 子面）：`url( … )` 未引号 token 形/引号函数
/// 形 ∪ 裸字符串形；裸 ident 拒（`banana.png` 锚定）。
fn valid_url_value(s: &str) -> bool {
    let t = s.trim();
    let b = t.as_bytes();
    if b.len() >= 5 && b[..3].to_ascii_lowercase().as_slice() == b"url" {
        let mut j = 3;
        while j < b.len() && (b[j] as char).is_whitespace() {
            j += 1;
        }
        if j < b.len() && b[j] == b'(' {
            let mut i = j + 1;
            let mut stack = Vec::new();
            if !scan_url_after_open(b, &mut i, &mut stack) {
                return false;
            }
            if i == b.len() {
                return true;
            }
            // 引号函数形：`url(` 已入栈，余段（串 token + 闭括号/后续）交通用
            // 尾扫描收尾——custom-property-animation-image/url `url("https://…")`
            // 语料锚定（单发 `i == b.len()` 判定会漏扫余段）。
            return scan_declaration_tail(b, &mut i, &mut stack);
        }
    }
    valid_string_token(t)
}

/// <image> 值面（css-images-3 §3 <image> 生产式子面）：url() 形 ∪ 渐变/图像
/// 函数族 ident( 非空参数 )；裸 ident（`banana.png`）与 `none` 关键字拒。
fn valid_image_value(s: &str) -> bool {
    let t = s.trim();
    if valid_url_value(t) {
        return true;
    }
    let b = t.as_bytes();
    if b.is_empty() || !(b[0].is_ascii_alphabetic() || b[0] == b'-' || b[0] == b'_' || b[0] >= 0x80) {
        return false;
    }
    let mut i = 0usize;
    while i < b.len() && is_ident_char_byte(b[i]) {
        i += 1;
    }
    let name = t[..i].to_ascii_lowercase();
    if !matches!(
        name.as_str(),
        "linear-gradient"
            | "radial-gradient"
            | "conic-gradient"
            | "repeating-linear-gradient"
            | "repeating-radial-gradient"
            | "repeating-conic-gradient"
            | "image"
            | "image-set"
            | "paint"
            | "cross-fade"
            | "element"
            | "light-dark"
            | "-webkit-gradient"
            | "-webkit-linear-gradient"
            | "-webkit-radial-gradient"
            | "-webkit-cross-fade"
            | "-webkit-image-set"
    ) || i >= b.len()
        || b[i] != b'('
    {
        return false;
    }
    valid_bracketed_args(t, i)
}

/// <transform-function> 值面：ident( 非空参数 balanced )（`scale()` 空参拒）。
fn valid_transform_function(s: &str) -> bool {
    let t = s.trim();
    let b = t.as_bytes();
    if b.is_empty() || !(b[0].is_ascii_alphabetic() || b[0] == b'-' || b[0] == b'_' || b[0] >= 0x80) {
        return false;
    }
    let mut i = 0usize;
    while i < b.len() && is_ident_char_byte(b[i]) {
        i += 1;
    }
    if i >= b.len() || b[i] != b'(' {
        return false;
    }
    valid_bracketed_args(t, i)
}

/// `ident(` 后参数段门：括号平衡（字符串感知）+ 参数非空白空 + 尾 `)` 后无残余。
/// i 入参指向 `(` 位置。
fn valid_bracketed_args(t: &str, open: usize) -> bool {
    let b = t.as_bytes();
    let mut depth = 0i32;
    let mut saw_value = false;
    let mut i = open;
    while i < b.len() {
        let c = b[i];
        if c == b'"' || c == b'\'' {
            if !scan_string_token(b, &mut i) {
                return false;
            }
            saw_value = true;
            continue;
        }
        match c {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => {
                depth -= 1;
                if depth == 0 {
                    return saw_value && t[i + 1..].trim().is_empty();
                }
                if depth < 0 {
                    return false;
                }
            }
            _ if !(c as char).is_whitespace() => saw_value = true,
            _ => {}
        }
        i += 1;
    }
    false
}

/// <transform-list> 值面：≥1 个空白分隔 transform-function（token 感知切分——
/// 函数参数内空白不分隔；`translateX(2px) rotate(20deg)` 双函数合法）。
fn valid_transform_list_value(s: &str) -> bool {
    let items = split_value_items(s, false);
    !items.is_empty() && items.iter().all(|it| valid_transform_function(it))
}

/// 顶层分隔切分（字符串/括号感知）：comma=true 按 `,`（depth0、串外），false
/// 按空白 run。逗号形保留空段（空段下游严格门必拒）；空白形滤空段。
fn split_value_items(s: &str, comma: bool) -> Vec<&str> {
    let b = s.as_bytes();
    let mut items: Vec<&str> = Vec::new();
    let mut depth = 0i32;
    let mut start = 0usize;
    let mut i = 0usize;
    while i < b.len() {
        let c = b[i];
        if c == b'"' || c == b'\'' {
            i += 1;
            while i < b.len() {
                if b[i] == b'\\' {
                    i += 1;
                    if i < b.len() {
                        i += utf8_char_len(b[i]);
                    }
                    continue;
                }
                let q = b[i];
                i += 1;
                if q == c || q == b'\n' || q == b'\r' || q == 0x0C {
                    break;
                }
            }
            continue;
        }
        match c {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth -= 1,
            _ => {}
        }
        let is_sep = depth == 0 && (if comma { c == b',' } else { (c as char).is_whitespace() });
        if is_sep {
            let piece = s[start..i].trim();
            if comma || !piece.is_empty() {
                items.push(piece);
            }
            i += 1;
            start = i;
            continue;
        }
        i += 1;
    }
    let last = s[start..].trim();
    if comma || !last.is_empty() {
        items.push(last);
    }
    items
}

/// CSS 注释剥离（css-syntax-3 §4.2：`/* … */` → 单空白）。字符串 token 内
/// `/*` 非注释（字符串感知）；未闭合注释剥至 EOF。
fn strip_css_comments(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = String::with_capacity(s.len());
    let mut i = 0usize;
    while i < b.len() {
        let c = b[i];
        if c == b'"' || c == b'\'' {
            let start = i;
            i += 1;
            while i < b.len() {
                if b[i] == b'\\' {
                    i += 1;
                    if i < b.len() {
                        i += utf8_char_len(b[i]);
                    }
                    continue;
                }
                let q = b[i];
                i += 1;
                if q == c || q == b'\n' || q == b'\r' || q == 0x0C {
                    break;
                }
            }
            out.push_str(s.get(start..i).unwrap_or(&s[start..]));
        } else if c == b'/' && b.get(i + 1) == Some(&b'*') {
            i += 2;
            while i < b.len() && !(b[i] == b'*' && b.get(i + 1) == Some(&b'/')) {
                i += 1;
            }
            if i < b.len() {
                i += 2;
            }
            out.push(' ');
        } else {
            let end = (i + utf8_char_len(c)).min(b.len());
            // end 恒字符边界（合法 UTF-8 首字节 + char_len）；unwrap_or 的兜底
            // 参数急切求值会先切 s[i..i+1]，多字节字符（🤔）即越界 panic——直接切。
            out.push_str(&s[i..end]);
            i = end;
        }
    }
    out
}

/// 值内 var() 引用探测（initial-value 禁 var()——`var(--foo)`/`var(invalid var
/// ref)`/`foo var(--foo, bla)` 语料锚定；ci 函数名；字符串内不触发）。
fn contains_var_function(s: &str) -> bool {
    let lower = s.to_ascii_lowercase();
    let b = lower.as_bytes();
    let mut i = 0usize;
    let mut in_str: u8 = 0;
    while i < b.len() {
        let c = b[i];
        if in_str != 0 {
            if c == b'\\' {
                i += 1;
                if i < b.len() {
                    i += utf8_char_len(b[i]);
                }
                continue;
            }
            if c == in_str {
                in_str = 0;
            }
            i += 1;
            continue;
        }
        match c {
            b'"' | b'\'' => {
                in_str = c;
                i += 1;
            }
            b'v' if b[i..].starts_with(b"var(") => return true,
            _ => i += 1,
        }
    }
    false
}

/// 字符串 token 扫描（css-syntax-3 §4.3.2 consume-string-token）：`\` 转义消费
/// 一完整字符（`\`+换行 = 行续接，不判 bad）；裸换行 = bad-string false；
/// EOF 未闭合 = 合法 true（`"` 单引号字符语料锚定）。出参 i = token 后字节。
fn scan_string_token(b: &[u8], i: &mut usize) -> bool {
    let quote = b[*i];
    *i += 1;
    while *i < b.len() {
        let c = b[*i];
        if c == b'\\' {
            *i += 1;
            if *i < b.len() {
                *i += utf8_char_len(b[*i]);
            }
            continue;
        }
        if c == quote {
            *i += 1;
            return true;
        }
        if c == b'\n' || c == b'\r' || c == 0x0C {
            return false;
        }
        *i += 1;
    }
    true
}

/// `url(` 后内容门（css-syntax-3 §4.3.6 consume-url-token）：前导空白后引号 =
/// 函数形（url( 本体入括号栈，交回通用扫描）；未引号内容：引号/`(` 即 bad、
/// 空白后须直达 `)`（`url(moo '')` bad-url 锚定）、EOF = bad。
fn scan_url_after_open(b: &[u8], i: &mut usize, stack: &mut Vec<u8>) -> bool {
    let mut j = *i;
    while j < b.len() && (b[j] as char).is_whitespace() {
        j += 1;
    }
    if j < b.len() && (b[j] == b'"' || b[j] == b'\'') {
        stack.push(b'(');
        *i = j;
        return true;
    }
    let mut content = false;
    while j < b.len() {
        let c = b[j];
        if c == b')' {
            *i = j + 1;
            return true;
        }
        if c == b'"' || c == b'\'' || c == b'(' {
            return false;
        }
        if (c as char).is_whitespace() {
            if !content {
                return false;
            }
            while j < b.len() && (b[j] as char).is_whitespace() {
                j += 1;
            }
            if j < b.len() && b[j] == b')' {
                *i = j + 1;
                return true;
            }
            return false;
        }
        if c == b'\\' {
            j += 1;
            if j >= b.len() {
                return false;
            }
            j += utf8_char_len(b[j]);
            content = true;
            continue;
        }
        content = true;
        j += 1;
    }
    false
}

/// ident 字符（css-syntax-3 §4.3.3 `<ident-char>` 子面——ASCII 段 + U+0080 以上）。
fn is_ident_char_byte(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_' || c == b'-' || c >= 0x80
}

/// universal initial-value 的 <declaration-value> 门（css-syntax-3 §5.2 生产式
/// 最小面 + declaration 上下文坏面）：bad-string（串内裸换行）、bad-url、不对应
/// 闭括号（`([)]` 锚定）、顶层 `;`（`semi;colon` 锚定）、顶层 `!`（`whee!` 锚定）
/// → false；未匹配开括号合法（`unmatched opening bracket is valid :(` 锚定）；
/// `url(` + 空白 + 引号 = 函数形合法。
fn valid_declaration_value(s: &str) -> bool {
    let b = s.as_bytes();
    let mut stack: Vec<u8> = Vec::new();
    let mut i = 0usize;
    scan_declaration_tail(b, &mut i, &mut stack)
}

/// 通用值尾扫描（`<declaration-value>` 循环体共享面）：串 token 跳读、url( ci
/// 特判交 [`scan_url_after_open`]、括号栈配对、顶层 `;`/`!` 拒。调用方可预置
/// 栈与 i（valid_url_value 引号函数形续扫）。EOF 未闭合括号放行（css-variables-1
/// custom property 值面 permissive——upstream register-property-syntax-parsing
/// `assert_valid("*", "unmatched opening bracket is valid :(")` 锚定）。
/// <https://drafts.csswg.org/css-variables-1/#syntax>
fn scan_declaration_tail(b: &[u8], i: &mut usize, stack: &mut Vec<u8>) -> bool {
    while *i < b.len() {
        let c = b[*i];
        match c {
            b'"' | b'\'' => {
                if !scan_string_token(b, i) {
                    return false;
                }
            }
            _ if c.is_ascii_alphabetic() || c == b'_' || c == b'-' || c >= 0x80 => {
                // ident 起始：url( 特判（ci，§4.3.6 url token）；其余 ident 跳过。
                let start = *i;
                while *i < b.len() && is_ident_char_byte(b[*i]) {
                    *i += 1;
                }
                if b[start..*i].to_ascii_lowercase().as_slice() == b"url" && *i < b.len() {
                    let mut j = *i;
                    while j < b.len() && (b[j] as char).is_whitespace() {
                        j += 1;
                    }
                    if j < b.len() && b[j] == b'(' {
                        *i = j + 1;
                        if !scan_url_after_open(b, i, stack) {
                            return false;
                        }
                    }
                }
            }
            b'(' | b'[' | b'{' => {
                stack.push(c);
                *i += 1;
            }
            b')' | b']' | b'}' => {
                let open = match c {
                    b')' => b'(',
                    b']' => b'[',
                    _ => b'{',
                };
                if stack.pop() != Some(open) {
                    return false;
                }
                *i += 1;
            }
            b';' if stack.is_empty() => return false,
            b'!' if stack.is_empty() => return false,
            _ => *i += 1,
        }
    }
    true
}

/// UTF-8 首字节 → 完整字符字节长（续字节/非法首字节按 1 容忍——扫描面不做
/// 严格编码校验，&str 输入已保证合法编码）。
fn utf8_char_len(c: u8) -> usize {
    match c {
        0x00..=0x7F => 1,
        0xC0..=0xDF => 2,
        0xE0..=0xEF => 3,
        0xF0..=0xF7 => 4,
        _ => 1,
    }
}

/// 注册门单值严格校验（css-properties-values-api-1 §supported-syntax-strings
/// 分型子面 + 语料硬化）。raw 须已注释剥离；返回 canonical 串（与 lenient
/// 计算面同 format 口径——注册门只加严接收性，不改串化形）。k240：注册校验
/// 通道无 DOM 视图，calc_eval_strict 恒传 None——tree-counting 形（裸函数/
/// 含叶 calc）维持拒收语义（computed 面消费 ctx.sibling 求值，两通道分权）。
fn strict_scalar(kind: TypeKind, raw: &str) -> Option<String> {
    let v = raw.trim();
    match kind {
        TypeKind::Integer => {
            // 整数 token 裸面（`1.0`/`1e0` 拒）；calc 数字族放行
            //（`calc(3.1415)` 语料锚定合法——used-time 取整）。
            if valid_integer_token(v) {
                return Some(format!("{}", v.parse::<f64>().ok()?.round() as i64));
            }
            match calc_eval_strict(v, None)? {
                CalcAtom::Num(n) => Some(format!("{}", n.round() as i64)),
                _ => None,
            }
        }
        TypeKind::Number => {
            if valid_number_token(v) {
                return Some(super::computed_style::format_num(v.parse::<f64>().ok()?, ""));
            }
            match calc_eval_strict(v, None)? {
                CalcAtom::Num(n) => Some(super::computed_style::format_num(n, "")),
                _ => None,
            }
        }
        TypeKind::Length | TypeKind::LengthPercentage => {
            let allow_pct = kind == TypeKind::LengthPercentage;
            let a = match calc_eval_strict(v, None) {
                Some(a) => a,
                None => strict_length_atom(v, allow_pct)?,
            };
            match a {
                CalcAtom::Len(n) => Some(super::computed_style::format_num(n, "px")),
                CalcAtom::Pct(n) if allow_pct => Some(super::computed_style::format_num(n, "%")),
                CalcAtom::MixedLenPct(..) if allow_pct => Some(v.to_string()),
                _ => None,
            }
        }
        TypeKind::Percentage => {
            if let Some(num) = v.strip_suffix('%') {
                let n = num.trim().parse::<f64>().ok()?;
                return Some(super::computed_style::format_num(n, "%"));
            }
            match calc_eval_strict(v, None)? {
                CalcAtom::Pct(n) => Some(super::computed_style::format_num(n, "%")),
                _ => None,
            }
        }
        TypeKind::Angle => {
            if let Some(deg) = parse_angle(v) {
                return Some(super::computed_style::format_num(deg, "deg"));
            }
            match calc_eval_strict(v, None)? {
                CalcAtom::Angle(deg) => Some(super::computed_style::format_num(deg, "deg")),
                _ => None,
            }
        }
        TypeKind::Time => {
            if let Some(sec) = parse_time(v) {
                return Some(super::computed_style::format_num(sec, "s"));
            }
            match calc_eval_strict(v, None)? {
                CalcAtom::Time(sec) => Some(super::computed_style::format_num(sec, "s")),
                _ => None,
            }
        }
        TypeKind::Resolution => {
            if let Some(dppx) = parse_resolution(v) {
                return Some(super::computed_style::format_num(dppx, "dppx"));
            }
            match calc_eval_strict(v, None)? {
                CalcAtom::Res(dppx) => Some(super::computed_style::format_num(dppx, "dppx")),
                _ => None,
            }
        }
        // 色面复用 lenient 通道（parse_color 全色面 + rgb/rgba canonical 同形；
        // 色串化不消费 font/lh ctx——缺省 ctx 形即可）。
        TypeKind::Color => canonicalize_scalar(TypeKind::Color, v, RegCtx::with_font(16.0)),
        TypeKind::TransformFunction => valid_transform_function(v).then(|| v.to_string()),
        TypeKind::TransformList => valid_transform_list_value(v).then(|| v.to_string()),
        TypeKind::StringKind => {
            // 串 canonical：解码 token 后双引号重串化（css-syntax-3
            // #serialize-a-string——CSS 源单引号形 `'foo'` 计算形 `"foo"`，
            // corpus at-property.html `<string>+/#` 族钉形）。注册门引号文法
            // 已保证首 token 为串，防御臂原样回落。
            valid_string_token(v).then(|| match zero_css_parser::Tokenizer::new(v).collect_tokens().first() {
                Some(zero_css_parser::Token::String(s)) => {
                    format!("\"{}\"", zero_css_parser::tokenizer::escape_css_string(s))
                }
                _ => v.to_string(),
            })
        }
        TypeKind::CustomIdent => valid_custom_ident_value(v).then(|| v.to_string()),
        TypeKind::UrlKind => valid_url_value(v).then(|| v.to_string()),
        TypeKind::ImageKind => valid_image_value(v).then(|| v.to_string()),
    }
}

/// 注册门分量校验（列表 token 感知切分逐项 [`strict_scalar`]；ident 字面量
/// 解码后大小写敏感全等——`Foo | bar`/`foo` 拒、`bAnAnA`/`bAnAnA` 收锚定）。
fn strict_component(comp: &SyntaxComponent, raw: &str) -> Option<String> {
    match comp.kind {
        None => {
            // ident 字面量：Single 整值解码全等；列表形 token 感知切分逐项
            // 解码全等（`foo+`/`foo foo foo`、`--foo+`/`--foo --foo` 锚定）。
            match comp.list {
                ListMarker::Single => {
                    let decoded = decode_css_ident(raw.trim());
                    (decoded == comp.ident).then(|| raw.trim().to_string())
                }
                list => {
                    let parts: Vec<&str> = split_value_items(raw, list == ListMarker::Comma);
                    if parts.is_empty() {
                        return None;
                    }
                    parts
                        .iter()
                        .all(|p| decode_css_ident(p) == comp.ident)
                        .then(|| raw.trim().to_string())
                }
            }
        }
        Some(kind) => match comp.list {
            ListMarker::Single => strict_scalar(kind, raw),
            ListMarker::Space => {
                let parts: Vec<&str> = split_value_items(raw, false);
                if parts.is_empty() {
                    return None;
                }
                parts
                    .iter()
                    .map(|p| strict_scalar(kind, p))
                    .collect::<Option<Vec<_>>>()
                    .map(|v| v.join(" "))
            }
            ListMarker::Comma => {
                let parts: Vec<&str> = split_value_items(raw, true);
                if parts.is_empty() {
                    return None;
                }
                parts
                    .iter()
                    .map(|p| strict_scalar(kind, p))
                    .collect::<Option<Vec<_>>>()
                    .map(|v| v.join(", "))
            }
        },
    }
}

/// 注册 initial-value 严格门（css-properties-values-api-1 §register 值可解析 +
/// register-property-syntax-parsing 语料硬化）：var() 引用禁；universal 形走
/// <declaration-value> 生产式 + CSS 宽关键字整值禁；combined 形逐备选严格分型。
/// 返回 canonical 串。与 lenient 计算面分离——声明值消费（[`computed_value`]）
/// 不经本门（var() 已由样式引擎替换、em→px 按元素上下文求值）。
fn validate_initial_strict(syntax: &SyntaxDescriptor, value: &str) -> Option<String> {
    let stripped = strip_css_comments(value);
    if contains_var_function(&stripped) {
        return None;
    }
    match syntax {
        SyntaxDescriptor::Universal => {
            // CSS 宽关键字整值判按 trim 形；坏 token 扫描用原值（`"\n` 尾随
            // 换行属串内证据——trim 会把 bad-string 吃成 EOF 合法串，语料锚定
            // 非法面）。
            if css_wide_keyword_value(stripped.trim()) {
                return None;
            }
            valid_declaration_value(&stripped).then(|| stripped.trim().to_string())
        }
        SyntaxDescriptor::Normal => None,
        SyntaxDescriptor::Combined(components) => components.iter().find_map(|comp| strict_component(comp, &stripped)),
    }
}

/// 注册名清单（`@property` 规则通道 ∪ JS 通道；规则通道优先语义在 [`lookup`]）。
fn registered_names() -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    RULE_REGISTRY.with(|r| out.extend(r.borrow().keys().cloned()));
    REGISTRY.with(|r| {
        for k in r.borrow().keys() {
            if !out.iter().any(|x| x == k) {
                out.push(k.clone());
            }
        }
    });
    out
}

/// var() 替换视图（刀 ATP-R2）：注册属性以计算值参与替换（css-properties-
/// values-api-1 §computation——registered property substitutes as a token
/// sequence equivalent to its computed value）：
/// - 已声明且无 var：计算值覆盖（含 var 形保留原文——替换期经本视图递归，
///   引用项已覆盖为计算值）；
/// - 已声明计算失败（guaranteed-invalid）：移除（css-variables-1 undefined
///   语义——consumer fallback 生效；"serialized as the empty string" 消费面
///   同形锚定）；
/// - 未声明：注入 initial 计算形（无 initial/guaranteed-invalid 不注入——
///   `var(--123px, 6px)` → `123px` 非 fallback 锚定）。
///
/// 注册表空 → 原样克隆（零注册面零额外行为）。
/// <https://drafts.css-houdini.org/css-properties-values-api-1/#computation-of-computed-values>
pub(crate) fn substitution_view(
    map: &std::collections::HashMap<String, String>,
    ctx: RegCtx,
) -> std::collections::HashMap<String, String> {
    let mut out = map.clone();
    let names = registered_names();
    if names.is_empty() {
        return out;
    }
    for name in names {
        let Some(entry) = lookup(&name) else {
            continue;
        };
        let raw = out.get(&name).cloned();
        match raw.as_deref() {
            Some(r) if !contains_var_function(r) => match canonicalize_value(&entry.syntax, r, ctx) {
                Some(v) => {
                    out.insert(name, v);
                }
                None => {
                    out.remove(&name);
                }
            },
            Some(_) => {}
            None => {
                if let Some(iv) = entry.initial_computed.as_deref()
                    && let Some(v) = canonicalize_value(&entry.syntax, iv, ctx)
                {
                    out.insert(name, v);
                }
            }
        }
    }
    out
}

/// 注册属性计算值串化（gCS `--` 分支消费；刀 ATP-R2 var() 替换面接入）：
///
/// 1. 替换视图（[`substitution_view`]）下 var() 完整替换（css-variables-1
///    使用点解析——注册名以计算值参与替换，未声明注入 initial 计算形）；
/// 2. 按 syntax 分型串化（§computation-of-computed-values）；
/// 3. 兜底序（var-reference-registered-properties 页双锚定）：
///    - 直 DECL 不合 syntax（无 var）→ guaranteed-invalid `''`；
///    - 声明含 var、替换后不合 syntax / 替换失败（css-variables-1 invalid at
///      computed-value time）→ initial 计算形兜底（inherits:false 口径；
///      inherits:true 祖先链传播 FIXME(regprop-inherit) 同源挂账——
///      `--registered-length-invalid` → initial `'15px'` 锚定）；
///    - 无声明值 → initial 计算形（修复前 raw 回显）。
///
/// 未注册返 None（调用方走既有未注册 `--` 路径）。
pub(crate) fn computed_value(
    name: &str,
    custom_properties: &std::collections::HashMap<String, String>,
    ctx: RegCtx,
) -> Option<String> {
    let (syntax, initial) = registration_of(name)?;
    let raw = custom_properties.get(name);
    // k136 P2F 根修（css-properties-values-api-1 §3 computed value ×
    // css-pseudo-4 §highlight-cascade）：声明值为 CSS-wide 关键字 `initial`
    // → 归入 unset 臂路由注册初值（highlight-cascade-010 `--x: initial`
    // 槽存储形——b0 规则解析弃置时读形回落元素级 unset 兜底偶然绿，k136
    // `::spelling-error` 规则存活后槽侧关键字直入分型失败）。关键字不分型
    // 对全 syntax 生效（CSS-wide 关键字语义先于 syntax 分型，
    // §3 computation 步骤 2）；`inherit`/`unset`/`revert` 需父链计算值，
    // 本读形无父 ctx FIXME(k136+) 维持现路径。
    let initial_keyword = raw.map(|v| v.trim().eq_ignore_ascii_case("initial")).unwrap_or(false);
    let resolved = if initial_keyword {
        None
    } else {
        raw.map(|v| {
            zero_style_system::resolve_var_checked(v, &substitution_view(custom_properties, ctx)).unwrap_or_default()
        })
    };
    let declared_has_var = raw.map(|v| contains_var_function(v)).unwrap_or(false);
    Some(match resolved.as_deref() {
        // 无声明值 / 替换失败（guaranteed-invalid）→ initial 计算形兜底。
        None | Some("") => canonicalize_value(&syntax, initial.as_deref().unwrap_or(""), ctx).unwrap_or_default(),
        Some(v) => match canonicalize_value(&syntax, v, ctx) {
            Some(x) => x,
            // 替换成功但不合 syntax：声明含 var → initial（invalid at
            // computed-value time）；直 DECL → guaranteed-invalid `''`。
            None if declared_has_var => {
                canonicalize_value(&syntax, initial.as_deref().unwrap_or(""), ctx).unwrap_or_default()
            }
            None => String::new(),
        },
    })
}

/// 值按 syntax 分型串化（含列表展开；`|` 组合按首个可解析的备选分型）。
fn canonicalize_value(syntax: &SyntaxDescriptor, value: &str, ctx: RegCtx) -> Option<String> {
    match syntax {
        SyntaxDescriptor::Universal | SyntaxDescriptor::Normal => Some(value.trim().to_string()),
        SyntaxDescriptor::Combined(components) => components
            .iter()
            .find_map(|comp| canonicalize_component(comp, value, ctx)),
    }
}

/// 单分量串化（含 +/# 列表展开）。
fn canonicalize_component(comp: &SyntaxComponent, value: &str, ctx: RegCtx) -> Option<String> {
    match comp.kind {
        None => {
            // ident 字面量：相等即原样；不等落下一备选。
            (value.trim() == comp.ident).then(|| value.trim().to_string())
        }
        Some(kind) => match comp.list {
            ListMarker::Single => canonicalize_scalar(kind, value, ctx),
            // transform 空白列表走括号深度 0 切分（`matrix(1, 0, …)` 类函数内
            // 空白不可切——`<transform-function>+` `translateX(10%) scale(2)` 形）。
            ListMarker::Space if matches!(kind, TypeKind::TransformList | TypeKind::TransformFunction) => {
                canonicalize_transform_value(value, ctx)
            }
            // 列表切分走 token 感知 [`split_value_items`]（与注册门
            // [`strict_component`] 单源同刀 ATP-R2 P2F 根修——`<color>#`
            // `rgb(255, 0, 0), rgb(0, 255, 0)` 函数内逗号/空白不可切，
            // css-properties-values-api-1 §animation 列表分项语义）。
            ListMarker::Space => {
                let parts: Vec<&str> = split_value_items(value, false);
                if parts.is_empty() {
                    return None;
                }
                parts
                    .iter()
                    .map(|p| canonicalize_scalar(kind, p, ctx))
                    .collect::<Option<Vec<_>>>()
                    .map(|v| v.join(" "))
            }
            ListMarker::Comma => {
                let parts: Vec<&str> = split_value_items(value, true);
                if parts.is_empty() {
                    return None;
                }
                parts
                    .iter()
                    .map(|p| canonicalize_scalar(kind, p, ctx))
                    .collect::<Option<Vec<_>>>()
                    .map(|v| v.join(", "))
            }
        },
    }
}

/// 注册属性分型插值（`interpolate_property_value` `--` 臂消费；None = 不可插值，
/// 调用方回落 css-values-4 §8.5.6 离散翻转）。
///
/// 语义（css-properties-values-api-1 §animation + css-values-4 §8.5.6）：
/// - universal/normal/ident 字面量失配 → 离散（None）；
/// - 同型标量 lerp（angle/color/number/integer/length/percentage/time/resolution）；
/// - px↔% 混合 → calc 混合形（`calc(a% + bpx)` 最短十进制）；
/// - 列表（+/#）逐分量同型 lerp，计数失配 → 离散；
/// - transform-list/function 委托既有 transform_interp 通道；
/// - 组合（`|`）按首个两侧可插值的备选；全不可插值 → 离散。
pub(crate) fn interpolate(name: &str, from: &str, to: &str, t: f64, font_size_px: f64) -> Option<String> {
    let (syntax, _initial) = registration_of(name)?;
    interpolate_syntax(&syntax, from, to, t, font_size_px)
}

/// 按 syntax 分型插值。
fn interpolate_syntax(syntax: &SyntaxDescriptor, from: &str, to: &str, t: f64, font_size_px: f64) -> Option<String> {
    match syntax {
        SyntaxDescriptor::Universal | SyntaxDescriptor::Normal => None,
        SyntaxDescriptor::Combined(components) => components
            .iter()
            .find_map(|comp| interpolate_component(comp, from, to, t, font_size_px)),
    }
}

/// 单分量插值。
fn interpolate_component(comp: &SyntaxComponent, from: &str, to: &str, t: f64, font_size_px: f64) -> Option<String> {
    match comp.kind {
        None => (from.trim() == to.trim() && from.trim() == comp.ident).then(|| comp.ident.clone()),
        Some(kind) => match comp.list {
            ListMarker::Single => interpolate_scalar(kind, from, to, t, font_size_px),
            // 刀 k265b：切分改顶层感知 [`split_value_items`]（括号/串感知）——
            // 裸 `split(',')`/`split_whitespace` 会切开 `rgb(100, 100, 100)` 项内
            // 逗号/空白，项数虚增恒不等 → 整值离散（color#/+ plain 2+2F 根因，
            // canonicalize 通道同助手）。
            ListMarker::Space => {
                let f = split_value_items(from, false);
                let v = split_value_items(to, false);
                if f.len() != v.len() || f.is_empty() {
                    return None;
                }
                let out: Option<Vec<String>> = f
                    .iter()
                    .zip(v.iter())
                    .map(|(a, b)| interpolate_scalar(kind, a.trim(), b.trim(), t, font_size_px))
                    .collect();
                out.map(|v| v.join(" "))
            }
            ListMarker::Comma => {
                let f = split_value_items(from, true);
                let v = split_value_items(to, true);
                if f.len() != v.len() || f.is_empty() {
                    return None;
                }
                let out: Option<Vec<String>> = f
                    .iter()
                    .zip(v.iter())
                    .map(|(a, b)| interpolate_scalar(kind, a.trim(), b.trim(), t, font_size_px))
                    .collect();
                out.map(|v| v.join(", "))
            }
        },
    }
}

/// k264：TypeKind ↔ css-values-4 §10.5 型别表族判（fold_math_endpoint /
/// supports_declaration 共享面——sign(X) 恒 <number>、abs(A) 随同族实参）。
/// FIXME(k264-lenpct)：LengthPercentage 族粗判不拒 px/% 混合形对纯 <length>
/// 槽（spec <length> 语法拒 % 混合）；语料端点纯角族，混合形维持直通。
fn math_family_matches(kind: TypeKind, fam: zero_css_parser::values::CalcMathType) -> bool {
    matches!(
        (kind, fam),
        (TypeKind::Angle, zero_css_parser::values::CalcMathType::Angle)
            | (
                TypeKind::Length | TypeKind::LengthPercentage,
                zero_css_parser::values::CalcMathType::LengthPercentage
            )
            | (
                TypeKind::Number | TypeKind::Integer,
                zero_css_parser::values::CalcMathType::Number
            )
            | (TypeKind::Time, zero_css_parser::values::CalcMathType::Time)
            | (TypeKind::Resolution, zero_css_parser::values::CalcMathType::Resolution)
    )
}

/// 角度单位记号探测（token 感知——数字段紧邻单位段、单位段后须边界字符；
/// `180deg` 命中、`20rem`/`sign(`/`180degree` 不命中）。
fn contains_angle_unit_token(s: &str) -> bool {
    let lower = s.to_ascii_lowercase();
    let b = lower.as_bytes();
    let units: [&[u8]; 4] = [b"deg", b"grad", b"rad", b"turn"];
    let n = b.len();
    for i in 0..n {
        if !b[i].is_ascii_digit() && b[i] != b'.' {
            continue;
        }
        let mut j = i;
        while j < n && (b[j].is_ascii_digit() || b[j] == b'.') {
            j += 1;
        }
        if j == i {
            continue;
        }
        for u in units {
            if b[j..].starts_with(u) {
                let after = j + u.len();
                if after >= n || !(b[after].is_ascii_alphanumeric() || b[after] == b'_' || b[after] >= 0x80) {
                    return true;
                }
            }
        }
    }
    false
}

/// k264：家族判 + 角族弧度数形兜底——css-parser parse 侧 deg/grad/rad/turn
/// 原子即 Number 化弧度（无 Angle CalcExpr 变体），乘积/函数族产物类型塌缩
/// Number（rlib 探针 `calc(sign(20rem - 20px) * 180deg)` type=Number
/// eval=π 锚定）；原串含角度单位记号即认角族。裸 number 形 `calc(5)` 无单位
/// 记号不认——spec <angle> 槽拒裸数。FIXME(k264-fam)：sign(Xdeg) 产物亦
/// <number>，`calc(sign(20deg) * 5)` 会被本兜底误认角族（语料无锚；spec
/// 精确分型待 CalcExpr 角度变体）。
fn math_family_accepts(kind: TypeKind, fam: zero_css_parser::values::CalcMathType, raw: &str) -> bool {
    if math_family_matches(kind, fam) {
        return true;
    }
    matches!(
        (kind, fam),
        (TypeKind::Angle, zero_css_parser::values::CalcMathType::Number)
    ) && contains_angle_unit_token(raw)
}

/// k264：math-function 端点折叠（css-values-4 §10——WPT variables-animation-
/// math-functions 端点 `calc(sign(20rem - 20px) * 180deg)` 形；裸 token 端点
/// parse_math_function 不中恒 None → 调用方原串直通零漂移）。求值用名义
/// ctx（font/root 16px、视口 REGISTER_NOMINAL_VIEWPORT 同注册门口径）；
/// 角族 parse 侧已 Number 化弧度 → deg 折回。家族不匹/含 %（parent_length
/// 无基线）不折叠 → 离散 fallback。
/// <https://drafts.csswg.org/css-values-4/#sign-funcs>
fn fold_math_endpoint(kind: TypeKind, s: &str) -> Option<String> {
    let expr = zero_css_parser::values::parse_math_function(s.trim())?;
    if !math_family_accepts(kind, zero_css_parser::values::calc_expr_math_type(&expr), s.trim()) {
        return None;
    }
    // FIXME(k264-lenpct)：MTLength 族粗判不拒 px/% 混合形对纯 <length> 槽
    //（spec <length> 语法拒 % 混合）；语料端点纯角族，混合形维持直通。
    let ctx = zero_css_parser::values::CalcContext {
        font_size: Some(16.0),
        root_font_size: Some(16.0),
        viewport_width: Some(REGISTER_NOMINAL_VIEWPORT.0),
        viewport_height: Some(REGISTER_NOMINAL_VIEWPORT.1),
        ..Default::default()
    };
    let v = zero_css_parser::values::eval_calc_with_context(&expr, &ctx)?;
    Some(match kind {
        TypeKind::Angle => super::computed_style::format_num(v * 180.0 / std::f64::consts::PI, "deg"),
        TypeKind::Time => super::computed_style::format_num(v, "s"),
        TypeKind::Resolution => super::computed_style::format_num(v, "dppx"),
        TypeKind::Length | TypeKind::LengthPercentage => super::computed_style::format_num(v, "px"),
        _ => super::computed_style::format_num(v, ""),
    })
}

/// 标量分型插值。
fn interpolate_scalar(kind: TypeKind, from: &str, to: &str, t: f64, font_size_px: f64) -> Option<String> {
    let lerp = |a: f64, b: f64| a + (b - a) * t;
    // k264：math-function 端点折叠（本文件 fold_math_endpoint）——先折叠后走
    // 既有裸 token 解析，非 math 形零漂移。
    let from = fold_math_endpoint(kind, from).unwrap_or_else(|| from.to_string());
    let to = fold_math_endpoint(kind, to).unwrap_or_else(|| to.to_string());
    let (from, to) = (from.as_str(), to.as_str());
    match kind {
        TypeKind::Angle => Some(super::computed_style::format_num(
            lerp(parse_angle(from.trim())?, parse_angle(to.trim())?),
            "deg",
        )),
        TypeKind::Time => Some(super::computed_style::format_num(
            lerp(parse_time(from.trim())?, parse_time(to.trim())?),
            "s",
        )),
        TypeKind::Resolution => Some(super::computed_style::format_num(
            lerp(parse_resolution(from.trim())?, parse_resolution(to.trim())?),
            "dppx",
        )),
        TypeKind::Number => Some(super::computed_style::format_num(
            lerp(from.trim().parse::<f64>().ok()?, to.trim().parse::<f64>().ok()?),
            "",
        )),
        TypeKind::Integer => Some(format!(
            "{}",
            lerp(from.trim().parse::<f64>().ok()?, to.trim().parse::<f64>().ok()?).round() as i64
        )),
        TypeKind::Percentage => {
            let f = from.trim().strip_suffix('%')?.trim().parse::<f64>().ok()?;
            let v = to.trim().strip_suffix('%')?.trim().parse::<f64>().ok()?;
            Some(super::computed_style::format_num(lerp(f, v), "%"))
        }
        TypeKind::Length => {
            let f = parse_lp(from.trim(), font_size_px)?;
            let v = parse_lp(to.trim(), font_size_px)?;
            match (f, v) {
                ((a, "px"), (b, "px")) => Some(super::computed_style::format_num(lerp(a, b), "px")),
                // <length> 语法 %-端点非法——组合形落 LengthPercentage 臂（interpolate_syntax
                // 分量按注册文法分派，此臂只承接纯 <length>）。
                _ => None,
            }
        }
        TypeKind::LengthPercentage => {
            // 刀 k265b：混形端点扩展——裸 token 解析失败落 [`parse_lp_mixed`]
            //（ADD 端点预合成串 `calc(a% + bpx)` / IC 端点改写形回流本臂，
            // web-animations-1 §5.4.4 端点预合成 × css-values-4 §8.5.6
            // interpolation-calc 混合）。纯形对保持既有单形串化零漂移。
            let f = parse_lp(from.trim(), font_size_px);
            let v = parse_lp(to.trim(), font_size_px);
            match (f, v) {
                (Some((a, "px")), Some((b, "px"))) => Some(super::computed_style::format_num(lerp(a, b), "px")),
                (Some((a, "%")), Some((b, "%"))) => Some(super::computed_style::format_num(lerp(a, b), "%")),
                // px↔% 混合 / calc 混形端点 → 分量 lerp → calc(a% + bpx)
                //（css-values-4 §8.5.6 interpolation-calc；语料 0%→100px at .5
                // 期望 `calc(50% + 50px)` 形，串化与加法臂同 [`render_lp_mixed`]）。
                _ => {
                    let rep = |s: &str| -> Option<(f64, f64)> {
                        match parse_lp(s, font_size_px) {
                            Some((v, "%")) => Some((v, 0.0)),
                            Some((v, _)) => Some((0.0, v)),
                            // parse_lp_mixed 返回 (px, pct)——此处统一 (pct, px) 序。
                            None => parse_lp_mixed(s, font_size_px).map(|(px, pct)| (pct, px)),
                        }
                    };
                    let (fp, fx) = rep(from.trim())?;
                    let (tp, tx) = rep(to.trim())?;
                    Some(render_lp_mixed(lerp(fp, tp), lerp(fx, tx)))
                }
            }
        }
        TypeKind::Color => {
            // css-parser 全色面（命名色/函数形）→ render Color u8 通道 lerp →
            // rgb/rgba canonical（语料期望 `rgb(128, 0, 0)` 整型面；alpha<1 走
            // 最短十进制 serialize_alpha 口径）。
            let f = color_channels(from)?;
            let v = color_channels(to)?;
            let (r, g, b, a) = (lerp(f.0, v.0), lerp(f.1, v.1), lerp(f.2, v.2), lerp(f.3, v.3));
            if a >= 255.0 {
                Some(format!(
                    "rgb({}, {}, {})",
                    r.round() as u8,
                    g.round() as u8,
                    b.round() as u8
                ))
            } else {
                Some(format!(
                    "rgba({}, {}, {}, {})",
                    r.round() as u8,
                    g.round() as u8,
                    b.round() as u8,
                    super::canvas::serialize_alpha(a.round() as u8)
                ))
            }
        }
        TypeKind::TransformList | TypeKind::TransformFunction => {
            // k239：matrix_fallback=false——注册面维持既有离散语义（css-properties-
            // values-api-1 四子型连续轴外离散；异种升级不入此通道零回归）。
            // 刀 k265b：前缀垫齐——ADD 单 kf 面 implicit-from=U（arity N）与预合成
            // 端点 U⊕T＝concat（arity M>N）长度失配，短列表函数族序列为长列表前缀
            // 时补恒等函数后逐项 lerp（见 [`pad_prefix_transform_pair`]）。
            let (f, v) = pad_prefix_transform_pair(from, to);
            crate::animation::transform_interp::interpolate_transform_value(&f, &v, t, false)
        }
        // 引号串/ident/url()/image：离散插值（css-properties-values-api-1 §animation
        // 「either the value is interpolated or discrete」——四子型无连续轴）。
        TypeKind::StringKind | TypeKind::CustomIdent | TypeKind::UrlKind | TypeKind::ImageKind => None,
    }
}

/// 色值端点解析 → (r, g, b, a 0-255)（css-parser 全色面 + render 解析）。
fn color_channels(s: &str) -> Option<(f64, f64, f64, f64)> {
    let cv = zero_css_parser::values::parse_color(s.trim())?;
    let c = crate::paint::color_value_to_render(&cv);
    Some((c.r as f64, c.g as f64, c.b as f64, c.a as f64))
}

// ── 刀 k265b（wptfyi-css，2026-12-04）：registered custom property 加法域 ──
// css-properties-values-api-1 §animation + web-animations-1 §5.4.4 addition /
// web-animations-2 §3.4 iteration composite——注册 syntax 分型加法（animation.rs
// ANIMCOMP 域门 `--` 准入后由 [`crate::animation::compose_animation_value`]
// `--` 臂与 tick IC 变体消费）。
// <https://drafts.css-houdini.org/css-properties-values-api-1/#animation-of-custom-properties>
// <https://drafts.csswg.org/web-animations-1/#combining-values>

/// registered custom property 加法（composite add/accumulate 端点预合成）：
/// 标量同单位数值加；LP 分量加（px/% 各自相加，混形 serialize `calc(a% + bpx)`
/// 与插值臂串化同形，可回流 [`parse_lp_mixed`]）；Color 逐通道加并终值钳
/// [0,255]；transform-list = 列表拼接（tl-single ADD 期望 `translateX(100px)
/// translateX(250px)` 锚定 concat）；transform-function 同名单函数参数加
///（scale 恒等中心 a+b−1）。列表（`+`/`#`）逐项加，项数不等 → None（长度不等
/// 离散语义保持）。任一型不可加（string/ident/url/image、matrix/3D 函数、组合
/// 文法无可加分量、未注册）→ None，调用方回落动画值原样（replace 等效退化）。
pub(crate) fn add_values(name: &str, a: &str, b: &str) -> Option<String> {
    let (syntax, _) = registration_of(name)?;
    add_by_syntax(&syntax, a.trim(), b.trim(), false)
}

/// iterationComposite accumulate 组合（web-animations-2 §3.4 iteration 累加）：
/// 与 [`add_values`] 同型，唯 transform-list 组合语义为**同名函数逐参加**
///（scale a+b−1——tl-multi IC 期望 `scale(9.5)` = lerp(3⊕7, 4⊕7, .5) 锚定）
/// 而非列表拼接。
pub(crate) fn accumulate_values(name: &str, a: &str, b: &str) -> Option<String> {
    let (syntax, _) = registration_of(name)?;
    add_by_syntax(&syntax, a.trim(), b.trim(), true)
}

/// 按注册文法分型加法（组合文法取首个两侧可加分量，[`interpolate_syntax`] 同法）。
fn add_by_syntax(syntax: &SyntaxDescriptor, a: &str, b: &str, acc: bool) -> Option<String> {
    match syntax {
        SyntaxDescriptor::Universal | SyntaxDescriptor::Normal => None,
        SyntaxDescriptor::Combined(components) => components.iter().find_map(|comp| add_by_component(comp, a, b, acc)),
    }
}

/// 单分量加法（列表 marker 逐项，项数不等 → None）。
fn add_by_component(comp: &SyntaxComponent, a: &str, b: &str, acc: bool) -> Option<String> {
    let kind = comp.kind?;
    match comp.list {
        ListMarker::Single => add_scalar(kind, a, b, acc),
        ListMarker::Space => {
            let f = split_value_items(a, false);
            let v = split_value_items(b, false);
            if f.len() != v.len() || f.is_empty() {
                return None;
            }
            let out: Option<Vec<String>> = f
                .iter()
                .zip(v.iter())
                .map(|(x, y)| add_scalar(kind, x.trim(), y.trim(), acc))
                .collect();
            out.map(|v| v.join(" "))
        }
        ListMarker::Comma => {
            let f = split_value_items(a, true);
            let v = split_value_items(b, true);
            if f.len() != v.len() || f.is_empty() {
                return None;
            }
            let out: Option<Vec<String>> = f
                .iter()
                .zip(v.iter())
                .map(|(x, y)| add_scalar(kind, x.trim(), y.trim(), acc))
                .collect();
            out.map(|v| v.join(", "))
        }
    }
}

/// 标量分型加法。`acc` 仅区分 transform-list 组合语义（拼接 vs 同名逐参加）。
fn add_scalar(kind: TypeKind, a: &str, b: &str, acc: bool) -> Option<String> {
    let fmt = super::computed_style::format_num;
    match kind {
        TypeKind::Angle => Some(fmt(parse_angle(a)? + parse_angle(b)?, "deg")),
        TypeKind::Time => Some(fmt(parse_time(a)? + parse_time(b)?, "s")),
        TypeKind::Resolution => Some(fmt(parse_resolution(a)? + parse_resolution(b)?, "dppx")),
        TypeKind::Number => Some(fmt(a.trim().parse::<f64>().ok()? + b.trim().parse::<f64>().ok()?, "")),
        TypeKind::Integer => Some(format!(
            "{}",
            (a.trim().parse::<f64>().ok()? + b.trim().parse::<f64>().ok()?).round() as i64
        )),
        TypeKind::Percentage => Some(fmt(pct_value(a)? + pct_value(b)?, "%")),
        TypeKind::Length => {
            let (x, xu) = parse_lp(a, 16.0)?;
            let (y, yu) = parse_lp(b, 16.0)?;
            // <length> 语法纯 px 加法域（% 端点非法，interpolate_scalar Length
            // 臂同界）。
            if xu != "px" || yu != "px" {
                return None;
            }
            Some(fmt(x + y, "px"))
        }
        TypeKind::LengthPercentage => {
            let rep = |s: &str| -> Option<(f64, f64, bool, bool)> {
                match parse_lp(s, 16.0) {
                    Some((v, "%")) => Some((v, 0.0, true, false)),
                    Some((v, _)) => Some((0.0, v, false, true)),
                    None => parse_lp_mixed(s, 16.0).map(|(px, pct)| (pct, px, true, true)),
                }
            };
            let (ap, ax, apc, apx) = rep(a)?;
            let (bp, bx, bpc, bpx) = rep(b)?;
            let (p, x) = (ap + bp, ax + bx);
            // 纯形对保持单形串化（px+px → px、%+% → %）；混形 calc 与插值臂同形。
            Some(if !(apc || bpc) {
                fmt(x, "px")
            } else if !(apx || bpx) {
                fmt(p, "%")
            } else {
                render_lp_mixed(p, x)
            })
        }
        TypeKind::Color => {
            let x = color_channels(a)?;
            let y = color_channels(b)?;
            Some(render_rgb_channels(x.0 + y.0, x.1 + y.1, x.2 + y.2, x.3 + y.3))
        }
        TypeKind::TransformList => {
            let fl = parse_transform_list(a)?;
            let tl = parse_transform_list(b)?;
            if acc {
                Some(super::computed_style::transform_to_css(
                    &zero_css_parser::values::TransformValue::List(accumulate_transform_lists(&fl, &tl)?),
                ))
            } else {
                // 加法 = 列表拼接（css-transforms addition；`none` 一侧 = 空表恒等）。
                let mut out = fl;
                out.extend(tl);
                Some(super::computed_style::transform_to_css(
                    &zero_css_parser::values::TransformValue::List(out),
                ))
            }
        }
        TypeKind::TransformFunction => {
            // 同名单函数参数加（语料 translateX/scale；异名 → None）。
            let fl = parse_transform_list(a)?;
            let tl = parse_transform_list(b)?;
            if fl.len() != 1 || tl.len() != 1 {
                return None;
            }
            Some(super::computed_style::transform_to_css(
                &zero_css_parser::values::TransformValue::List(accumulate_transform_lists(&fl, &tl)?),
            ))
        }
        // 引号串/ident/url()/image 无定义加法（css-properties-values-api-1 §animation
        // 四子型离散域）。
        TypeKind::StringKind | TypeKind::CustomIdent | TypeKind::UrlKind | TypeKind::ImageKind => None,
    }
}

/// `50%` → 50.0（css-values-4 §percentage 数值域）。
fn pct_value(s: &str) -> Option<f64> {
    s.trim().strip_suffix('%')?.trim().parse::<f64>().ok()
}

/// rgb/rgba 通道终值串化（钳 [0,255] 后整型面；alpha<255 走最短十进制
/// serialize_alpha 口径，与 [`interpolate_scalar`] Color 臂同形）。
fn render_rgb_channels(r: f64, g: f64, b: f64, a: f64) -> String {
    let cl = |v: f64| v.round().clamp(0.0, 255.0) as u8;
    if a >= 255.0 {
        format!("rgb({}, {}, {})", cl(r), cl(g), cl(b))
    } else {
        format!(
            "rgba({}, {}, {}, {})",
            cl(r),
            cl(g),
            cl(b),
            super::canvas::serialize_alpha(cl(a))
        )
    }
}

/// LP 混形串化（% 分量优先：px≈0 → 纯 % 形、负 px → `calc(a% - bpx)`、否则
/// `calc(a% + bpx)`——与 [`interpolate_scalar`] LengthPercentage 混形臂同串化器，
/// 期望串 `calc(250% + 100px)` 锚定）。
fn render_lp_mixed(pct: f64, px: f64) -> String {
    let fmt = super::computed_style::format_num;
    if px.abs() < 1e-9 {
        fmt(pct, "%")
    } else if px < 0.0 {
        format!("calc({} - {})", fmt(pct, "%"), fmt(-px, "px"))
    } else {
        format!("calc({} + {})", fmt(pct, "%"), fmt(px, "px"))
    }
}

/// LP 混形 calc 端点解析 → (px, pct)：`calc(a% + bpx)`/`calc(a% - bpx)` 及两项
/// 反序形（插值臂/加法臂串化形，css-values-4 §8.5.6 interpolation-calc 混合）。
/// 两项上限、无括号嵌套；单位域 %/px/em/rem（font 相对按名义 16px 折 px，与
/// [`parse_lp`] 同口径）；其余 → None（调用方回落离散/原文）。
fn parse_lp_mixed(s: &str, font_size_px: f64) -> Option<(f64, f64)> {
    let rest = s.trim().strip_prefix("calc(")?.trim_start();
    let rest = rest.strip_suffix(')')?.trim();
    if rest.contains('(') {
        return None; // 函数/嵌套形不认
    }
    let b = rest.as_bytes();
    let mut px = 0.0f64;
    let mut pct = 0.0f64;
    let mut seen = 0usize;
    let mut sign = 1.0f64;
    let mut i = 0usize;
    while i < b.len() {
        while i < b.len() && (b[i] == b' ' || b[i] == b'\t') {
            i += 1;
        }
        if i >= b.len() {
            break;
        }
        if seen > 0 {
            // 项间符号（canonical 形空格分隔 +/-）
            if b[i] != b'+' && b[i] != b'-' {
                return None;
            }
            sign = if b[i] == b'-' { -1.0 } else { 1.0 };
            i += 1;
            while i < b.len() && (b[i] == b' ' || b[i] == b'\t') {
                i += 1;
            }
        }
        let start = i;
        while i < b.len() && (b[i].is_ascii_digit() || b[i] == b'.' || b[i] == b'-' || b[i] == b'+') {
            i += 1;
        }
        if i == start {
            return None;
        }
        let num: f64 = rest[start..i].parse().ok()?;
        let ustart = i;
        while i < b.len() && (b[i].is_ascii_alphabetic() || b[i] == b'%') {
            i += 1;
        }
        match &rest[ustart..i] {
            "%" => pct += sign * num,
            "px" => px += sign * num,
            "em" => px += sign * num * font_size_px,
            "rem" => px += sign * num * 16.0,
            _ => return None,
        }
        seen += 1;
        if seen > 2 {
            return None;
        }
    }
    (seen == 2).then_some((px, pct))
}

/// iterationComposite accumulate tick 值合成（web-animations-2 §3.4）：第
/// `iteration` 迭代（0 基，≥1 才进本臂）值 = lerp(F ⊕ acc, T ⊕ acc, t)，acc =
/// T 组合 `iteration` 次（线性域 ≡ lerp(F,T,t) ⊕ acc；angle IC 期望 250 =
/// lerp(200,300,.5) 锚定 acc=2×T）。Color 走 **post-add**：先 lerp(F,T,t) 再加
/// acc 通道、终值钳 [0,255]——端点预加形会让组合端点在 parse 时钳 255 截断
///（color# IC item2 期望 250 = lerp(200,300,.5)，需 >255 端点不钳）。其余型
/// 端点改写后走既有 [`interpolate_syntax`]（LP 混形 calc 端点回流
/// [`parse_lp_mixed`]；tl 同名函数逐参加）。未注册/不可加 → None，调用方回落
/// 既有插值通道（replace 语义，刀前行为）。
pub(crate) fn compose_accum_value(name: &str, from: &str, to: &str, t: f64, iteration: u64) -> Option<String> {
    let (syntax, _) = registration_of(name)?;
    let acc = fold_accumulate(name, to.trim(), iteration)?;
    // Color post-add 分型（含列表逐项）；其余型端点改写 + 既有插值通道。
    if let SyntaxDescriptor::Combined(components) = &syntax
        && let Some(comp) = components.iter().find(|c| c.kind == Some(TypeKind::Color))
    {
        return compose_accum_color(comp, from.trim(), to.trim(), &acc, t);
    }
    let f2 = accumulate_values(name, from.trim(), &acc)?;
    let t2 = accumulate_values(name, to.trim(), &acc)?;
    interpolate_syntax(&syntax, &f2, &t2, t, 16.0)
}

/// acc 折叠：T 组合 `iteration` 次（`iteration` ≥1 门由调用方保证；语料 seek
/// 2.5×dur → iteration=2 → 单次组合 = 2×T）。
fn fold_accumulate(name: &str, to: &str, iteration: u64) -> Option<String> {
    let mut acc = to.to_string();
    for _ in 1..iteration.max(1) {
        acc = accumulate_values(name, &acc, to)?;
    }
    Some(acc)
}

/// Color IC post-add 合成（单值/列表逐项；通道 lerp 后加 acc、终值钳 [0,255]）。
fn compose_accum_color(comp: &SyntaxComponent, from: &str, to: &str, acc: &str, t: f64) -> Option<String> {
    let scalar = |f: &str, v: &str, a: &str| -> Option<String> {
        let fv = color_channels(f)?;
        let tv = color_channels(v)?;
        let av = color_channels(a)?;
        let lerp = |x: f64, y: f64| x + (y - x) * t;
        Some(render_rgb_channels(
            lerp(fv.0, tv.0) + av.0,
            lerp(fv.1, tv.1) + av.1,
            lerp(fv.2, tv.2) + av.2,
            lerp(fv.3, tv.3) + av.3,
        ))
    };
    match comp.list {
        ListMarker::Single => scalar(from, to, acc),
        ListMarker::Space => {
            let f = split_value_items(from, false);
            let v = split_value_items(to, false);
            let a = split_value_items(acc, false);
            if f.len() != v.len() || a.len() != v.len() || f.is_empty() {
                return None;
            }
            let out: Option<Vec<String>> = f
                .iter()
                .zip(v.iter().zip(a.iter()))
                .map(|(x, (y, z))| scalar(x.trim(), y.trim(), z.trim()))
                .collect();
            out.map(|v| v.join(" "))
        }
        ListMarker::Comma => {
            let f = split_value_items(from, true);
            let v = split_value_items(to, true);
            let a = split_value_items(acc, true);
            if f.len() != v.len() || a.len() != v.len() || f.is_empty() {
                return None;
            }
            let out: Option<Vec<String>> = f
                .iter()
                .zip(v.iter().zip(a.iter()))
                .map(|(x, (y, z))| scalar(x.trim(), y.trim(), z.trim()))
                .collect();
            out.map(|v| v.join(", "))
        }
    }
}

/// transform 值解析 → 函数列表（`none` = 空表恒等；解析失败 → None）。
fn parse_transform_list(s: &str) -> Option<Vec<zero_css_parser::values::TransformFunction>> {
    match zero_css_parser::values::parse_transform(s.trim())? {
        zero_css_parser::values::TransformValue::List(l) => Some(l),
        zero_css_parser::values::TransformValue::None => Some(Vec::new()),
    }
}

/// transform 函数列表逐项同名加（`a.len() != b.len()` → None——tl accumulate
/// 端点改写前由 [`pad_additive_frames`] 垫齐；异名/异型函数 → None）。
fn accumulate_transform_lists(
    a: &[zero_css_parser::values::TransformFunction],
    b: &[zero_css_parser::values::TransformFunction],
) -> Option<Vec<zero_css_parser::values::TransformFunction>> {
    if a.len() != b.len() {
        return None;
    }
    a.iter()
        .zip(b.iter())
        .map(|(x, y)| add_transform_function(x, y))
        .collect()
}

/// transform 同名函数参数加（translate 族参数和、rotate/skew 角度和、scale 族
/// 恒等中心 a+b−1——css-transforms addition + web-animations-2 accumulation；
/// matrix/3D/perspective 无标量加法定义 → None 回落离散）。
fn add_transform_function(
    a: &zero_css_parser::values::TransformFunction,
    b: &zero_css_parser::values::TransformFunction,
) -> Option<zero_css_parser::values::TransformFunction> {
    use zero_css_parser::values::TransformFunction as Tf;
    Some(match (a, b) {
        (Tf::Translate(x, y), Tf::Translate(x2, y2)) => Tf::Translate(x + x2, y + y2),
        (Tf::TranslateMixed(ax, ap, ay, ayp), Tf::TranslateMixed(bx, bp, by, byp)) if ap == bp && ayp == byp => {
            Tf::TranslateMixed(ax + bx, *ap, ay + by, *ayp)
        }
        (Tf::TranslateXMixed(x, p), Tf::TranslateXMixed(y, q)) if p == q => Tf::TranslateXMixed(x + y, *p),
        (Tf::TranslateYMixed(x, p), Tf::TranslateYMixed(y, q)) if p == q => Tf::TranslateYMixed(x + y, *p),
        (Tf::TranslateX(x), Tf::TranslateX(y)) => Tf::TranslateX(x + y),
        (Tf::TranslateY(x), Tf::TranslateY(y)) => Tf::TranslateY(x + y),
        (Tf::Rotate(x), Tf::Rotate(y)) => Tf::Rotate(x + y),
        (Tf::RotateZ(x), Tf::RotateZ(y)) => Tf::RotateZ(x + y),
        // scale 恒等中心：s1 ⊕ s2 = s1 + s2 − 1（1 为恒等，tl-multi IC 锚定）。
        (Tf::Scale(x, xo), Tf::Scale(y, yo)) => {
            Tf::Scale(x + y - 1.0, xo.as_ref().zip(yo.as_ref()).map(|(p, q)| p + q - 1.0))
        }
        (Tf::ScaleX(x), Tf::ScaleX(y)) => Tf::ScaleX(x + y - 1.0),
        (Tf::ScaleY(x), Tf::ScaleY(y)) => Tf::ScaleY(x + y - 1.0),
        (Tf::ScaleZ(x), Tf::ScaleZ(y)) => Tf::ScaleZ(x + y - 1.0),
        (Tf::Skew(x, xo), Tf::Skew(y, yo)) => Tf::Skew(x + y, xo.as_ref().zip(yo.as_ref()).map(|(p, q)| p + q)),
        _ => return None,
    })
}

/// ADD 端点垫齐（tl 单 kf 面显式帧 concat 后与 neutral/underlying 帧 arity 失
/// 配——tl-single 单 kf ADD 期望 `translateX(100px) translateX(150px)`：F 垫
/// `translateX(0px)` 恒等后逐项 lerp）。仅 `<transform-list>` 单值形；取最长帧
/// 为模板，短帧按位置补同名恒等函数（translate 族 0、scale 族 1、rotate/skew
/// 0deg）。非该域 / 解析失败 → None（调用方跳过垫齐）。
pub(crate) fn pad_additive_frames(name: &str, vals: &[String]) -> Option<Vec<String>> {
    let (syntax, _) = registration_of(name)?;
    let SyntaxDescriptor::Combined(components) = &syntax else {
        return None;
    };
    components
        .iter()
        .find(|c| c.kind == Some(TypeKind::TransformList) && c.list == ListMarker::Single)?;
    let mut parsed: Vec<Vec<zero_css_parser::values::TransformFunction>> = Vec::with_capacity(vals.len());
    let mut max_len = 0usize;
    for v in vals {
        let l = parse_transform_list(v)?;
        max_len = max_len.max(l.len());
        parsed.push(l);
    }
    let tmpl = parsed.iter().find(|l| l.len() == max_len)?;
    let mut out = Vec::with_capacity(vals.len());
    for l in &parsed {
        if l.len() == max_len {
            out.push(super::computed_style::transform_to_css(
                &zero_css_parser::values::TransformValue::List(l.clone()),
            ));
            continue;
        }
        let mut padded = l.clone();
        for t_fn in &tmpl[l.len()..max_len] {
            padded.push(identity_transform_function(t_fn)?);
        }
        out.push(super::computed_style::transform_to_css(
            &zero_css_parser::values::TransformValue::List(padded),
        ));
    }
    Some(out)
}

/// 变元恒等函数（同变体保序——translate 族 0 / scale 族 1 / rotate·skew 0deg；
/// 3D/matrix/perspective 无恒等垫形 → None，调用方放弃垫齐）。
fn identity_transform_function(
    f: &zero_css_parser::values::TransformFunction,
) -> Option<zero_css_parser::values::TransformFunction> {
    use zero_css_parser::values::TransformFunction as Tf;
    Some(match f {
        Tf::Translate(_, _) => Tf::Translate(0.0, 0.0),
        Tf::TranslateMixed(_, ap, _, ayp) => Tf::TranslateMixed(0.0, *ap, 0.0, *ayp),
        Tf::TranslateXMixed(_, p) => Tf::TranslateXMixed(0.0, *p),
        Tf::TranslateYMixed(_, p) => Tf::TranslateYMixed(0.0, *p),
        Tf::TranslateX(_) => Tf::TranslateX(0.0),
        Tf::TranslateY(_) => Tf::TranslateY(0.0),
        Tf::Rotate(_) => Tf::Rotate(0.0),
        Tf::RotateZ(_) => Tf::RotateZ(0.0),
        Tf::Scale(_, o) => Tf::Scale(1.0, o.map(|_| 1.0)),
        Tf::ScaleX(_) => Tf::ScaleX(1.0),
        Tf::ScaleY(_) => Tf::ScaleY(1.0),
        Tf::ScaleZ(_) => Tf::ScaleZ(1.0),
        Tf::Skew(_, o) => Tf::Skew(0.0, o.map(|_| 0.0)),
        _ => return None,
    })
}

/// transform 函数族标签（前缀垫齐的逐位同族核：translate/scale/rotate/skew 四族；
/// matrix/3D/perspective 无恒等垫齐形 → None＝前缀不成立）。
fn transform_function_family(f: &zero_css_parser::values::TransformFunction) -> Option<&'static str> {
    use zero_css_parser::values::TransformFunction as Tf;
    Some(match f {
        Tf::Translate(_, _)
        | Tf::TranslateMixed(_, _, _, _)
        | Tf::TranslateXMixed(_, _)
        | Tf::TranslateYMixed(_, _)
        | Tf::TranslateX(_)
        | Tf::TranslateY(_) => "translate",
        Tf::Scale(_, _) | Tf::ScaleX(_) | Tf::ScaleY(_) | Tf::ScaleZ(_) => "scale",
        Tf::Rotate(_) | Tf::RotateZ(_) => "rotate",
        Tf::Skew(_, _) => "skew",
        _ => return None,
    })
}

/// `--` transform-list 插值前缀垫齐（刀 k265b，css-transforms-1 §2
/// interpolation-of-transforms 前缀规则）：ADD 单 kf 面 implicit-from=U（arity
/// N）与预合成端点 U⊕T＝concat（arity M>N）长度失配——短列表函数族序列为长
/// 列表前缀时，短列表按位补长列表剩余函数的恒等形后逐项 lerp（tl-single 单 kf
/// ADD 期望 `translateX(100px) translateX(150px)` ＝ lerp([tx100,tx0],
/// [tx100,tx300], .5) 锚定；tl-multi 同型）。型序列非前缀（replace 端点异型
/// matrix 面）或含不可垫齐函数 → 原样返回，len 失配离散回落语义不变。
/// <https://drafts.csswg.org/css-transforms-1/#interpolation-of-transforms>
fn pad_prefix_transform_pair(from: &str, to: &str) -> (String, String) {
    let (Some(fl), Some(tl)) = (parse_transform_list(from), parse_transform_list(to)) else {
        return (from.to_string(), to.to_string());
    };
    if fl.len() == tl.len() || fl.is_empty() || tl.is_empty() {
        return (from.to_string(), to.to_string());
    }
    let (short, long, short_is_from) = if fl.len() < tl.len() {
        (&fl, &tl, true)
    } else {
        (&tl, &fl, false)
    };
    let prefix_ok = short
        .iter()
        .zip(long.iter())
        .all(|(s, l)| transform_function_family(s) == transform_function_family(l));
    if !prefix_ok {
        return (from.to_string(), to.to_string());
    }
    let mut padded: Vec<zero_css_parser::values::TransformFunction> = short.clone();
    for l in &long[short.len()..] {
        match identity_transform_function(l) {
            Some(id) => padded.push(id),
            None => return (from.to_string(), to.to_string()),
        }
    }
    if short_is_from {
        (
            super::computed_style::transform_to_css(&zero_css_parser::values::TransformValue::List(padded)),
            to.to_string(),
        )
    } else {
        (
            from.to_string(),
            super::computed_style::transform_to_css(&zero_css_parser::values::TransformValue::List(padded)),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 刀 ATP-R2 computed_value 新签名钉测便捷形：空 custom_properties +
    /// 仅 font ctx（16px），declared None → 空表。
    fn cv(name: &str, declared: Option<&str>) -> Option<String> {
        let map = declared
            .map(|v| std::collections::HashMap::from([(name.to_string(), v.to_string())]))
            .unwrap_or_default();
        computed_value(name, &map, RegCtx::with_font(16.0))
    }

    #[test]
    fn test_syntax_grammar() {
        assert!(matches!(
            parse_syntax_descriptor("*"),
            Some(SyntaxDescriptor::Universal)
        ));
        assert!(matches!(
            parse_syntax_descriptor(" * "),
            Some(SyntaxDescriptor::Universal)
        ));
        assert!(matches!(
            parse_syntax_descriptor("normal"),
            Some(SyntaxDescriptor::Normal)
        ));
        assert!(parse_syntax_descriptor("length").is_none());
        assert!(parse_syntax_descriptor("").is_none());
        assert!(parse_syntax_descriptor("<length> | <percentage>").is_some());
        assert!(parse_syntax_descriptor("<length>+").is_some());
        assert!(parse_syntax_descriptor("<angle>#").is_some());
        assert!(parse_syntax_descriptor("thick | thin").is_some());
        assert!(parse_syntax_descriptor("default").is_none());
    }

    #[test]
    fn test_register_validation() {
        clear_all();
        // name 形。
        assert_eq!(
            register("no-dash", None, true, false, false, None),
            Err((RegErrorKind::Syntax, "Invalid property name"))
        );
        assert_eq!(
            register("", None, true, false, false, None),
            Err((RegErrorKind::Syntax, "Invalid property name"))
        );
        // '*' 可省 initial。
        assert!(register("--s1", Some("*"), true, false, false, None).is_ok());
        // typed 缺 initial → SyntaxError。
        assert!(register("--s2", Some("<length>"), true, false, false, None).is_err());
        // typed 缺 inherits 成员 → TypeError。
        assert!(register("--s3", Some("<length>"), false, false, true, Some("0px")).is_err());
        // typed 全参 → ok。
        assert!(register("--s4", Some("<length>"), true, false, true, Some("0px")).is_ok());
        // 重名 → InvalidModificationError。
        assert_eq!(
            register("--s4", Some("<percentage>"), true, false, true, Some("0%")),
            Err((RegErrorKind::InvalidModification, "Property is already registered"))
        );
        // 裸 component-name 字面量 → SyntaxError。
        assert!(register("--s5", Some("length"), true, false, true, Some("0px")).is_err());
    }

    /// k136 P2F 根修钉测（css-properties-values-api-1 §3 computed value ×
    /// css-pseudo-4 highlight-cascade-010 槽存储形）：声明值为 CSS-wide 关键字
    /// `initial` → 注册初值（关键字语义先于 syntax 分型，大小写不敏感）；
    /// unset 臂既有行为与常规声明不受扰对照。
    #[test]
    fn test_computed_value_initial_keyword_resolves_registration_initial() {
        clear_all();
        assert!(register("--xk", Some("<color>"), true, false, true, Some("rgb(0, 128, 0)")).is_ok());
        assert_eq!(cv("--xk", None), Some("rgb(0, 128, 0)".into()), "unset 臂既有行为");
        assert_eq!(
            cv("--xk", Some("initial")),
            Some("rgb(0, 128, 0)".into()),
            "initial 关键字→注册初值"
        );
        assert_eq!(
            cv("--xk", Some("  INITIAL  ")),
            Some("rgb(0, 128, 0)".into()),
            "关键字大小写不敏感"
        );
        assert_eq!(
            cv("--xk", Some("green")),
            Some("rgb(0, 128, 0)".into()),
            "常规声明不受扰"
        );
        clear_all();
    }

    #[test]
    fn test_canonicalize_and_interpolate() {
        clear_all();
        assert!(register("--a", Some("<angle>"), true, false, true, Some("100deg")).is_ok());
        assert_eq!(cv("--a", None), Some("100deg".into()));
        assert_eq!(cv("--a", Some("0.5turn")), Some("180deg".into()));
        assert_eq!(interpolate("--a", "100deg", "200deg", 0.5, 16.0), Some("150deg".into()));
        clear_all();
        assert!(register("--c", Some("<color>"), true, false, true, Some("rgb(0, 0, 0)")).is_ok());
        // 命名色串化（register-property.html 锚定 'green'→'rgb(0, 128, 0)'）。
        assert_eq!(cv("--c", Some("green")), Some("rgb(0, 128, 0)".into()));
        assert_eq!(
            interpolate("--c", "rgb(0, 0, 0)", "rgb(255, 0, 0)", 0.5, 16.0),
            Some("rgb(128, 0, 0)".into())
        );
        clear_all();
        assert!(register("--lp", Some("<length-percentage>"), true, false, true, Some("0px")).is_ok());
        // 0%→100px at .5 = calc(0% + 50px)（css-values-4 interpolation-calc：pct 分量
        // (1-t)·from + t·to 双侧独立）。
        assert_eq!(
            interpolate("--lp", "0%", "100px", 0.5, 16.0),
            Some("calc(0% + 50px)".into())
        );
        assert_eq!(interpolate("--lp", "50px", "100px", 0.5, 16.0), Some("75px".into()));
        clear_all();
        assert!(register("--l", Some("<angle>+"), true, false, true, Some("0deg")).is_ok());
        assert_eq!(
            interpolate("--l", "100deg 200deg", "300deg 400deg", 0.5, 16.0),
            Some("200deg 300deg".into())
        );
        clear_all();
        assert!(register("--cl", Some("<angle>#"), true, false, true, Some("0deg")).is_ok());
        assert_eq!(
            interpolate("--cl", "100deg, 200deg", "300deg, 400deg", 0.5, 16.0),
            Some("200deg, 300deg".into())
        );
    }

    /// 刀 RP1 注册门残面钉（register-property-syntax-parsing 语料锚定）——
    /// valid 群（曾拒今收：calc 分型/视口族/注释/转义 ident/虚线语法）与
    /// invalid 群（曾收今拒：CSS 宽关键字值/declaration 坏 token/typed 失配）。
    #[test]
    fn test_syntax_of_roundtrip() {
        // 刀 TD1：syntax 串化（shim computed 重ify / append 门消费面）——乘子直挂
        // 分量尾、ident 字面量保原文大小写、universal `*`、未注册 None。
        clear_all();
        assert!(register("--td1-a", Some("<length>+"), true, false, true, Some("10px")).is_ok());
        assert_eq!(syntax_of("--td1-a").as_deref(), Some("<length>+"));
        assert!(
            register(
                "--td1-b",
                Some("thing1 | THING2 | <url>#"),
                true,
                false,
                true,
                Some("thing1")
            )
            .is_ok()
        );
        assert_eq!(syntax_of("--td1-b").as_deref(), Some("thing1|THING2|<url>#"));
        assert!(register("--td1-c", Some("*"), true, false, false, None).is_ok());
        assert_eq!(syntax_of("--td1-c").as_deref(), Some("*"));
        assert_eq!(syntax_of("--td1-none"), None);
        assert_eq!(names_json(), "[\"--td1-a\",\"--td1-b\",\"--td1-c\"]");
    }

    #[test]
    fn test_register_gate_strict_faces() {
        clear_all();
        // —— valid 群
        let valid = [
            ("<length>", "10px /*:)*/"),
            ("<length>", " calc(-2px)"),
            ("<length>", "calc(2px*4 + 10px)"),
            ("<length>", "calc(7in - 12px)"),
            ("<length>+", "2px 7px calc(8px)"),
            ("<length>#", "2px, 7px, calc(8px)"),
            ("<length-percentage>", "calc(-11px + 10.4%)"),
            ("<length>", "10vmin"),
            ("<percentage> | <length>+", "calc(100vh - 10px) 30px"),
            ("<number>", "calc(1 / 2)"),
            ("<integer>", "calc(1)"),
            ("<integer>", "calc(3.1415 + 3.1415)"),
            ("<angle>", "calc(50grad + 3.14159rad)"),
            ("<time>", "calc(2s - 9ms)"),
            ("<resolution>", "3dPpX"),
            ("banana", "banan\\61"),
            ("foo+|bar", "foo foo foo"),
            ("--foo+", "--foo --foo"),
            ("<string>", "'foo bar"),
            ("<string># | <string>+", "\"foo\", 'bar"),
            ("<image>", "linear-gradient(yellow, blue)"),
            ("<image>", "light-dark(none, none)"),
            // 引号 url 函数形（custom-property-animation-image/url 电池 P2F 钉——
            // 单发 `i == b.len()` 判定漏扫引号余段；语料 url(a) 未引号形之外）。
            ("<image>", "url(\"https://example.com/from\")"),
            ("<url>", "url(\"https://example.com/to\")"),
            ("<image>+", "url(a) url(\"b\")"),
            ("<transform-list>", "translateX(2px) rotate(20deg)"),
            ("<custom-ident>", "banan\\61"),
            ("<length>", "0"),
            ("<number>", "-109"),
            // 转义 ident + 字面 emoji 值面（语料 \1F914 族；strip_css_comments
            // 多字节边界回归钉——unwrap_or 兜底急切求值曾在 emoji 上 panic）。
            ("\\1F914", "🤔"),
            ("hmm\\1F914", "hmm🤔"),
            ("\\1F914hmm", "🤔hmm"),
            ("\\1F914\\1F914", "🤔🤔"),
            ("\\1F914 hmm", "🤔hmm"),
            // 缺省 syntax = '*'（WebIDL 字典缺省 universal 面）。
            ("", ""),
        ];
        for (i, (syntax, value)) in valid.iter().enumerate() {
            let name = format!("--gv{}", i);
            let r = if syntax.is_empty() {
                register(&name, None, true, false, true, Some("undefined"))
            } else {
                register(&name, Some(syntax), true, false, true, Some(value))
            };
            assert!(r.is_ok(), "valid group #{}: {} / {}", i, syntax, value);
        }
        clear_all();
        // —— invalid 群
        let invalid = [
            (Some("*"), "initial"),
            (Some("*"), "inherit"),
            (Some("*"), "unset"),
            (Some("*"), "revert"),
            (Some("*"), "revert-layer"),
            (Some("*"), ")"),
            (Some("*"), "([)]"),
            (Some("*"), "whee!"),
            (Some("*"), "\"\n"),
            (Some("*"), "url(moo '')"),
            (Some("*"), "semi;colon"),
            (Some("*"), "var(invalid var ref)"),
            (Some("*"), "var(--foo)"),
            (Some("<custom-ident>"), "default"),
            (Some("<custom-ident>"), "INHERIT"),
            (Some("<custom-ident>+"), "foo initial bar"),
            (Some("<length>"), "var(--moo)"),
            (Some("<length>"), "10%"),
            (Some("<length>"), "10em"),
            (Some("<length>"), "calc(5px + 10%)"),
            (Some("<length>"), "calc(4px + 3em)"),
            (Some("<length>"), "10"),
            (Some("<length>+"), ""),
            (Some("<length-percentage>"), "calc(2px + 10% + 7ex)"),
            (Some("<percentage>"), "0"),
            (Some("<integer>"), "1.0"),
            (Some("<integer>"), "1e0"),
            (Some("<resolution>"), "-5.3dpcm"),
            (Some("<transform-function>"), "scale()"),
            (Some("<transform-list>"), "scale()"),
            (Some("<image>"), "banana.png"),
            (Some("<image>"), "none"),
            (Some("<url>"), "banana.png"),
            (Some("<string>"), "foo"),
            (Some("<string>"), "\"foo\" bar"),
            (Some("<string>"), "'foo' 2px"),
            (Some("<string>+"), "foo 'bar'"),
            (Some("<number>|foo"), "foo var(--foo, bla)"),
            (Some("Foo | bar"), "foo"),
            (Some("banana"), "bAnAnA"),
            // 乘子须紧邻分量（`<length> +` syntax 即非法）。
            (Some("<length> +"), "10px"),
            // 备选混合 run 逐项同族门（`1px 1%` 非 length+ 单族）。
            (Some("<integer>+ | <percentage>+ | <length>+ "), "1px 1%"),
            (Some("<integer>+ | <percentage>+ | <length>+ "), "1% 1px"),
            // 禁名 ci 面（语料 INHERIT/unsEt/REVert/deFAUlT 四形 + 裸 default
            // 语法分量禁；小写形由 valid_ident_literal 同门覆盖）。
            (Some("initial"), "initial"),
            (Some("<length>|INHERIT"), "10px"),
            (Some("<percentage>|unsEt"), "2%"),
            (Some("<color>|REVert"), "red"),
            (Some("<integer>|deFAUlT"), "1"),
            (Some("default"), "default"),
        ];
        for (i, (syntax, value)) in invalid.iter().enumerate() {
            let name = format!("--gi{}", i);
            let r = register(&name, *syntax, true, false, true, Some(value));
            assert!(r.is_err(), "invalid group #{}: {:?} / {}", i, syntax, value);
        }
        // 同 syntax 串合法形对照（`<integer>+ | <percentage>+ | <length>+ ` 带尾
        // 空白合法——整值单族 run 收）。
        assert!(
            register(
                "--gv-homogeneous",
                Some("<integer>+ | <percentage>+ | <length>+ "),
                true,
                false,
                true,
                Some("1")
            )
            .is_ok()
        );
        clear_all();
        // universal 坏形放行对照：`default` 非宽关键字值、未匹配开括号合法。
        assert!(register("--gu1", Some("*"), true, false, true, Some("default")).is_ok());
        assert!(
            register(
                "--gu2",
                Some("*"),
                true,
                false,
                true,
                Some("unmatched opening bracket is valid :(")
            )
            .is_ok()
        );
        clear_all();
    }

    // ── 刀 k265b：registered custom property 加法域钉测 ──

    /// add_values 分型加法（web-animations-1 §5.4.4）：标量同单位加 / LP 分量
    /// 加（混形 calc 串化）/ color 通道加 / tl concat / tf 同名加。
    /// 语料期望锚：pva additivity 页（angle 350 / LP calc(250% + 100px) /
    /// color rgb(200, 200, 200) / tl concat / tf 350）。
    #[test]
    fn test_k265b_add_values() {
        clear_all();
        assert!(register("--a1", Some("<angle>"), true, false, true, Some("100deg")).is_ok());
        assert_eq!(add_values("--a1", "200deg", "100deg").as_deref(), Some("300deg"));
        assert!(register("--a2", Some("<length-percentage>"), true, false, true, Some("100px")).is_ok());
        assert_eq!(
            add_values("--a2", "200%", "100px").as_deref(),
            Some("calc(200% + 100px)")
        );
        // 纯形对保持单形串化。
        assert_eq!(add_values("--a2", "50px", "60px").as_deref(), Some("110px"));
        assert_eq!(add_values("--a2", "50%", "60%").as_deref(), Some("110%"));
        assert!(register("--a3", Some("<color>"), true, false, true, Some("rgb(100, 100, 100)")).is_ok());
        assert_eq!(
            add_values("--a3", "rgb(50, 50, 50)", "rgb(150, 150, 150)").as_deref(),
            Some("rgb(200, 200, 200)")
        );
        assert!(
            register(
                "--a4",
                Some("<transform-list>"),
                true,
                false,
                true,
                Some("translateX(0px)")
            )
            .is_ok()
        );
        assert_eq!(
            add_values("--a4", "translateX(100px)", "translateX(250px)").as_deref(),
            Some("translateX(100px) translateX(250px)")
        );
        assert!(
            register(
                "--a5",
                Some("<transform-function>"),
                true,
                false,
                true,
                Some("translateX(0px)")
            )
            .is_ok()
        );
        assert_eq!(
            add_values("--a5", "translateX(100px)", "translateX(250px)").as_deref(),
            Some("translateX(350px)")
        );
        // 列表逐项加 + 项数不等 None。
        assert!(register("--a6", Some("<angle>+"), true, false, true, Some("50deg 100deg")).is_ok());
        assert_eq!(
            add_values("--a6", "150deg 200deg", "50deg 100deg").as_deref(),
            Some("200deg 300deg")
        );
        assert_eq!(add_values("--a6", "150deg", "50deg 100deg"), None);
        // 未注册 `--` → None（调用方回落动画值原样）。
        assert_eq!(add_values("--nope", "1deg", "2deg"), None);
        clear_all();
    }

    /// accumulate_values 与 add_values 分叉：transform-list 同名函数逐参加
    ///（scale 恒等中心 a+b−1——tl-multi IC 期望 scale(9.5) 锚定）。
    #[test]
    fn test_k265b_accumulate_values() {
        clear_all();
        assert!(
            register(
                "--c1",
                Some("<transform-list>"),
                true,
                false,
                true,
                Some("translateX(0px)")
            )
            .is_ok()
        );
        assert_eq!(
            accumulate_values("--c1", "translateX(0px) scale(3)", "translateX(200px) scale(4)").as_deref(),
            Some("translateX(200px) scale(6)")
        );
        assert_eq!(
            accumulate_values("--c1", "translateX(0px)", "translateX(100px)").as_deref(),
            Some("translateX(100px)")
        );
        assert!(register("--c2", Some("<angle>"), true, false, true, Some("0deg")).is_ok());
        assert_eq!(accumulate_values("--c2", "0deg", "100deg").as_deref(), Some("100deg"));
        clear_all();
    }

    /// compose_accum_value IC tick 合成：angle acc=2×T（i=2 lerp(200,300,.5)=250
    /// 语料锚）/ color post-add（lerp(0,100,.5)+200=250，>255 组合端点不截断）/
    /// LP 混形端点回流（calc(200%+50px)↔300% → calc(250% + 25px) 语料锚）。
    #[test]
    fn test_k265b_compose_accum_value() {
        clear_all();
        assert!(register("--d1", Some("<angle>"), true, false, true, Some("100deg")).is_ok());
        assert_eq!(
            compose_accum_value("--d1", "0deg", "100deg", 0.5, 2).as_deref(),
            Some("250deg")
        );
        assert!(register("--d2", Some("<color>"), true, false, true, Some("black")).is_ok());
        assert_eq!(
            compose_accum_value("--d2", "rgb(0, 0, 0)", "rgb(100, 100, 100)", 0.5, 2).as_deref(),
            Some("rgb(250, 250, 250)")
        );
        assert!(register("--d3", Some("<length-percentage>"), true, false, true, Some("100px")).is_ok());
        assert_eq!(
            compose_accum_value("--d3", "50px", "100%", 0.5, 2).as_deref(),
            Some("calc(250% + 25px)")
        );
        // 迭代 1（acc=1×T）与未注册回落 None。
        assert_eq!(
            compose_accum_value("--d1", "0deg", "100deg", 0.5, 1).as_deref(),
            Some("150deg")
        );
        assert_eq!(compose_accum_value("--nope", "0deg", "100deg", 0.5, 2), None);
        clear_all();
    }

    /// parse_lp_mixed：插值/加法臂串化形回流（% 先 + px 后、反序、负项）；
    /// 嵌套与单位域外不认。
    #[test]
    fn test_k265b_parse_lp_mixed() {
        assert_eq!(parse_lp_mixed("calc(200% + 50px)", 16.0), Some((50.0, 200.0)));
        assert_eq!(parse_lp_mixed("calc(50px + 200%)", 16.0), Some((50.0, 200.0)));
        assert_eq!(parse_lp_mixed("calc(200% - 50px)", 16.0), Some((-50.0, 200.0)));
        assert_eq!(parse_lp_mixed("calc(10% + 10%)", 16.0), Some((0.0, 20.0)));
        assert_eq!(parse_lp_mixed("calc(1em + 10%)", 16.0), Some((16.0, 10.0)));
        assert_eq!(parse_lp_mixed("200% + 50px", 16.0), None);
        assert_eq!(parse_lp_mixed("calc(100deg + 1px)", 16.0), None);
    }

    /// 刀 k265b 前缀垫齐：ADD 单 kf 面 implicit-from 与 concat 端点长度失配——
    /// 短列表函数族序列为长列表前缀 → 短侧补恒等（tl-single 单 kf ADD 锚定）；
    /// 异型非前缀（replace mismatch 矩阵面）与同长原样。
    #[test]
    fn test_k265b_pad_prefix_transform_pair() {
        // 前缀：from=[tx100] ⊂ to=[tx100,tx300] → from 垫 tx0
        let (f, v) = pad_prefix_transform_pair("translateX(100px)", "translateX(100px) translateX(300px)");
        assert_eq!(f, "translateX(100px) translateX(0px)");
        assert_eq!(v, "translateX(100px) translateX(300px)");
        // 反向：to 侧短 → to 垫
        let (f, v) = pad_prefix_transform_pair("translateX(100px) translateX(300px)", "translateX(100px)");
        assert_eq!(f, "translateX(100px) translateX(300px)");
        assert_eq!(v, "translateX(100px) translateX(0px)");
        // tl-multi 形：[tx,sc] ⊂ [tx,sc,tx,sc] → 垫 [tx0,sc1]
        let (f, _) = pad_prefix_transform_pair(
            "translateX(100px) scale(2)",
            "translateX(100px) scale(2) translateX(300px) scale(3)",
        );
        assert_eq!(f, "translateX(100px) scale(2) translateX(0px) scale(1)");
        // 异型非前缀：[tx,sc] vs [rot] 原样（离散回落不变）
        let (f, v) = pad_prefix_transform_pair("translateX(100px) scale(2)", "rotate(180deg)");
        assert_eq!(f, "translateX(100px) scale(2)");
        assert_eq!(v, "rotate(180deg)");
        // 同长原样
        let (f, v) = pad_prefix_transform_pair("translateX(1px)", "translateX(2px)");
        assert_eq!(f, "translateX(1px)");
        assert_eq!(v, "translateX(2px)");
    }
}
