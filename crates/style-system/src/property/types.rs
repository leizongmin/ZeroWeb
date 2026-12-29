//! CSS 属性定义和计算样式结构。
//!
//! 定义 `ComputedStyle` 结构体，包含所有 Tier 1 CSS 属性的 typed 字段，
//! 以及 `PropertyRegistry` 用于查询初始值和继承性。

pub use zero_css_parser::values::{
    self, AlignmentValue, BoxSizingValue, ClipPathRadius, ColorValue, ColumnCountValue, ColumnWidthValue, ContainValue,
    ContainerTypeValue, ContentValue, ContentVisibilityValue, CounterActionValue, DisplayValue, FilterValue,
    FlexDirectionValue, FlexWrapValue, FontFeatureSetting, FontFeatureSettingsValue, FontStyleValue,
    FontSynthesisValue, FontVariantAlternates, FontVariantAlternatesValue, FontVariantLigaturesValue,
    FontVariationSetting, FontVariationSettingsValue, FontWeightValue, LengthValue, ObjectFitValue,
    OverflowClipMarginBox, OverflowClipMarginValue, OverflowValue, PolygonFillRule, PositionValue, QuotesValue,
    RubyPositionValue, ScrollSnapAlignValue, ScrollSnapAxis, ScrollSnapStopValue, ScrollSnapTypeValue,
    TextEmphasisPositionValue, TextEmphasisStyleValue, VerticalAlignValue, VisibilityValue,
};

/// CSS border-style 值。
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum BorderStyleValue {
    /// none。
    None,
    /// hidden。
    Hidden,
    /// dotted。
    Dotted,
    /// dashed。
    Dashed,
    /// solid。
    Solid,
    /// double。
    Double,
    /// groove。
    Groove,
    /// ridge。
    Ridge,
    /// inset。
    Inset,
    /// outset。
    Outset,
}

/// CSS outline-style 值。
/// 与 BorderStyleValue 相同但不含 Hidden。
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum OutlineStyleValue {
    /// none。
    None,
    /// dotted。
    Dotted,
    /// dashed。
    Dashed,
    /// solid。
    Solid,
    /// double。
    Double,
    /// groove。
    Groove,
    /// ridge。
    Ridge,
    /// inset。
    Inset,
    /// outset。
    Outset,
    /// auto（CSS UI 4）—— UA-defined 描边样式，ZW 按 solid 渲染（典型焦点环）。R2379。
    Auto,
}

/// CSS line-height 值。
#[derive(Debug, Clone, PartialEq)]
pub enum LineHeightValue {
    /// normal。
    Normal,
    /// 无单位数值。
    Number(f64),
    /// 长度值。
    Length(LengthValue),
}

// rustc 1.99 移除浮点 Hash（NaN ≠ NaN / -0.0 == 0.0 违反契约）——Debug 串哈希：
// 确定性（shortest-roundtrip 跨运行稳定）含变体名与载荷文本；NaN 载荷并桶仅
// 影响 memo 命中率（非法 CSS 值），不产正确性问题。
impl std::hash::Hash for LineHeightValue {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        std::hash::Hash::hash(&format!("{self:?}"), state);
    }
}

/// CSS `font-size-adjust` metric（CSS Fonts 4）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FontSizeAdjustMetric {
    /// x-height / em。
    ExHeight,
    /// cap-height / em。
    CapHeight,
    /// "0" glyph advance / em。
    ChWidth,
    /// U+6C34 horizontal advance / em。
    IcWidth,
    /// U+6C34 vertical advance / em。
    IcHeight,
}

/// CSS `font-size-adjust` target source。
#[derive(Debug, Clone, PartialEq)]
pub enum FontSizeAdjustBasis {
    /// 显式 aspect value。
    Number(f64),
    /// 从 primary face 的对应 metric 读取 aspect value。
    FromFont,
    /// 延迟求值的 calc() 形（刀k326，css-values-4 §8.3：math function 在
    /// specified 面受理、范围钳制在计算值）——保原始 basis 文本，计算值
    /// 解析期按容器/字体语境求值（css-conditional-5 #container-lengths
    /// 容器查询单位）。求值不可决时串化保原文。
    Calc(String),
}

/// CSS font-size-adjust 值（CSS Fonts 4 §3.6）。
///
/// https://drafts.csswg.org/css-fonts-4/#font-size-adjust-prop
#[derive(Debug, Clone, PartialEq)]
pub enum FontSizeAdjustValue {
    /// none（初始值；不调整）。
    None,
    /// 可选 metric 与 target source；省略 metric 时使用 ex-height。
    Adjust {
        /// `None` 保留省略 metric 的序列化形式。
        metric: Option<FontSizeAdjustMetric>,
        /// 显式数值或 primary face metric。
        basis: FontSizeAdjustBasis,
    },
}

// rustc 1.99 移除浮点 Hash（NaN ≠ NaN / -0.0 == 0.0 违反契约）——Debug 串哈希：
// 确定性（shortest-roundtrip 跨运行稳定）含变体名与载荷文本；NaN 载荷并桶仅
// 影响 memo 命中率（非法 CSS 值），不产正确性问题。
impl std::hash::Hash for FontSizeAdjustValue {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        std::hash::Hash::hash(&format!("{self:?}"), state);
    }
}

impl FontSizeAdjustValue {
    /// 返回实际使用的 metric；省略时默认为 ex-height。
    pub fn metric(&self) -> Option<FontSizeAdjustMetric> {
        match self {
            Self::None => None,
            Self::Adjust { metric, .. } => Some(metric.unwrap_or(FontSizeAdjustMetric::ExHeight)),
        }
    }
}

/// CSS text-align 值。
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum TextAlignValue {
    /// left。
    Left,
    /// right。
    Right,
    /// center。
    Center,
    /// `-webkit-center`（Chromium `<center>` UA 值：居中块/行内内容，但 table 元素
    /// 继承时重置为 start；`center` 作者值则会继承进表格单元格）。
    /// <https://html.spec.whatwg.org/multipage/rendering.html#the-center-element>
    WebkitCenter,
    /// justify。
    Justify,
    /// justify-all（css-text-4 §text-align-property：justify 同时作用于最后一行）。
    /// <https://drafts.csswg.org/css-text-4/#text-align-property>
    JustifyAll,
    /// start。
    Start,
    /// end。
    End,
    /// match-parent（CSS Text 3 §6.1）。
    ///
    /// 行为同 inherit，但若继承到的值为 start/end，按**父元素 direction** 解析为 left/right
    /// （而非继承 start/end 由子元素自身 direction 在 layout 解析）。在 compute 阶段
    /// （`compute_inherited_style_with_quirks`）提前定型为具体 Left/Right/Center/Justify，
    /// 故正常路径 layout 阶段不会见到 MatchParent。
    MatchParent,
}

/// CSS text-decoration 值。
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum TextDecorationValue {
    /// none。
    None,
    /// underline。
    Underline,
    /// overline。
    Overline,
    /// line-through。
    LineThrough,
}

/// CSS text-decoration-line 值。
///
/// 支持多值组合（CSS Text Decoration §3：`underline overline line-through` 可任意组合），
/// 每条装饰线独立 flag。`none` = 全 false（无装饰）；obsolete `blink` 解析为全 false
/// （不渲染，与历史 `Blink => return` 行为一致）。driving: WPT css-text-decor
/// text-decoration-line-010/011/012/013（多值组合）。
#[derive(Debug, Clone, Copy, PartialEq, Default, Hash)]
pub struct TextDecorationLineValue {
    /// underline。
    pub underline: bool,
    /// overline。
    pub overline: bool,
    /// line-through。
    pub line_through: bool,
}

impl TextDecorationLineValue {
    /// `none`：无任何装饰线。
    pub const NONE: Self = Self {
        underline: false,
        overline: false,
        line_through: false,
    };

    /// 是否有任何装饰线（驱动绘制；用于 IFC 布局判断与 paint 早退）。
    pub fn has_any(&self) -> bool {
        self.underline || self.overline || self.line_through
    }
}

/// CSS text-decoration-style 值。
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum TextDecorationStyleValue {
    /// solid（默认）。
    Solid,
    /// double。
    Double,
    /// dotted。
    Dotted,
    /// dashed。
    Dashed,
    /// wavy。
    Wavy,
}

/// CSS text-decoration-thickness 值（CSS Text Decoration 4 §2.3）。R1402。
#[derive(Debug, Clone, PartialEq)]
pub enum TextDecorationThicknessValue {
    /// auto（默认）/ from-font：用字体度量厚度（ZW 近似 font_size×0.06）。
    Auto,
    /// 明确长度或百分比，paint used-value 阶段按字体上下文解析。
    Length(LengthValue),
}

// rustc 1.99 移除浮点 Hash（NaN ≠ NaN / -0.0 == 0.0 违反契约）——Debug 串哈希：
// 确定性（shortest-roundtrip 跨运行稳定）含变体名与载荷文本；NaN 载荷并桶仅
// 影响 memo 命中率（非法 CSS 值），不产正确性问题。
impl std::hash::Hash for TextDecorationThicknessValue {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        std::hash::Hash::hash(&format!("{self:?}"), state);
    }
}

/// CSS text-transform 的大小写变换分量（CSS Text 3 §3.1 `<transform-case>`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaseTransform {
    /// capitalize。
    Capitalize,
    /// uppercase。
    Uppercase,
    /// lowercase。
    Lowercase,
}

/// CSS text-transform 值。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextTransformValue {
    /// none。
    None,
    /// uppercase。
    Uppercase,
    /// lowercase。
    Lowercase,
    /// capitalize。
    Capitalize,
    /// full-width（CSS Text 3 §3.1：ASCII 可打印字符 U+0021–U+007E → 全角 U+FF01–U+FF5E，
    /// U+0020 空格 → 表意空格 U+3000）。
    FullWidth,
    /// full-size-kana（CSS Text 3 §3.1：小書き仮名 → 普通仮名）。
    FullSizeKana,
    /// math-auto（css-text-4 ED：数学排印自动变换，独占单关键字形——与 none
    /// 同规格，不可与 case/full-width/full-size-kana 组合）。变换执行未实现，
    /// 值文法/computed 串化先行（FIXME: apply 管线数学自动变换）。
    /// <https://drafts.csswg.org/css-text-4/#text-transform-property>
    MathAuto,
    /// R4381（CSS Text 3 §3.1：`<transform-case> || full-width || full-size-kana`）：
    /// 多值组合声明（如 `uppercase full-width`）。单关键字声明仍落上述单值变体
    /// （既有行为字节不变）；组件变换对字符作用域正交（case 只动 Latin、full-width
    /// 只动 ASCII 可打印+空格、full-size-kana 只动小書き仮名），apply 按
    /// case → full-width → full-size-kana 流水线序执行。
    Combined {
        /// 大小写变换分量（最多一个）。
        case: Option<CaseTransform>,
        /// full-width 分量。
        full_width: bool,
        /// full-size-kana 分量。
        full_size_kana: bool,
    },
}

// rustc 1.99 移除浮点 Hash（NaN ≠ NaN / -0.0 == 0.0 违反契约）——Debug 串哈希：
// 确定性（shortest-roundtrip 跨运行稳定）含变体名与载荷文本；NaN 载荷并桶仅
// 影响 memo 命中率（非法 CSS 值），不产正确性问题。
impl std::hash::Hash for TextTransformValue {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        std::hash::Hash::hash(&format!("{self:?}"), state);
    }
}

impl TextTransformValue {
    /// 把 `text` 按本 transform 值转换。
    ///
    /// 与 CSS Text 3 §3.1 一致：`None` 原样；`Uppercase`/`Lowercase` 走 Rust
    /// `char` 大小写折叠（覆盖 Latin/扩展 Latin 等基本多文种面）；`Capitalize`
    /// 把每个「词」首字母（前一字符为非字母数字边界后的首个字母）转 titlecase，
    /// 其余字符原样保留。
    ///
    /// 放在 style-system（非 engine/paint/helpers.rs）以便 layout-engine 在
    /// `collect_inline_items` 期也能调用——text-transform 须在**行断前**应用，
    /// 使 layout 用转换后文本宽度行断（R1012 Phase A IFC 统一首切）。
    pub fn apply(&self, text: &str) -> String {
        match self {
            TextTransformValue::None => text.to_string(),
            TextTransformValue::Uppercase => text.to_uppercase(),
            TextTransformValue::Lowercase => text.to_lowercase(),
            TextTransformValue::Capitalize => {
                let mut result = String::with_capacity(text.len());
                let mut prev_is_boundary = true;
                for ch in text.chars() {
                    if prev_is_boundary && ch.is_alphabetic() {
                        for c in ch.to_uppercase() {
                            result.push(c);
                        }
                    } else {
                        result.push(ch);
                    }
                    prev_is_boundary = !ch.is_alphanumeric();
                }
                result
            }
            TextTransformValue::FullWidth => apply_full_width(text),
            TextTransformValue::FullSizeKana => apply_full_size_kana(text),
            // FIXME: math-auto 变换执行未实现（数学排印字符映射），值文法先行
            // ——文本原样透传，与 none 同语义。
            TextTransformValue::MathAuto => text.to_string(),
            // R4381：组合值流水线（case → full-width → full-size-kana）。三组件作用域
            // 正交（case 只动 Latin、full-width 只动 U+0021–U+007E 与空格、kana 只动
            // 小書き仮名），序不影响结果；按规范文法序执行。driving: WPT
            // text-transform-multiple-001（`uppercase full-width` 等五组合）。
            TextTransformValue::Combined {
                case,
                full_width,
                full_size_kana,
            } => {
                let mut text = text.to_string();
                match case {
                    Some(CaseTransform::Uppercase) => text = text.to_uppercase(),
                    Some(CaseTransform::Lowercase) => text = text.to_lowercase(),
                    Some(CaseTransform::Capitalize) => {
                        let mut result = String::with_capacity(text.len());
                        let mut prev_is_boundary = true;
                        for ch in text.chars() {
                            if prev_is_boundary && ch.is_alphabetic() {
                                for c in ch.to_uppercase() {
                                    result.push(c);
                                }
                            } else {
                                result.push(ch);
                            }
                            prev_is_boundary = !ch.is_alphanumeric();
                        }
                        text = result;
                    }
                    None => {}
                }
                if *full_width {
                    text = apply_full_width(&text);
                }
                if *full_size_kana {
                    text = apply_full_size_kana(&text);
                }
                text
            }
        }
    }

    /// R4381：是否为「无变换」值（`none`）。组合值任一分量存在即非 none。
    pub fn is_none(&self) -> bool {
        matches!(self, TextTransformValue::None)
    }

    /// R4381：CSS 序列化（getComputedStyle 语义）：组合值按文法序
    /// `<transform-case>`、`full-width`、`full-size-kana` 以空格连接；
    /// 单值原样；`none` → "none"。
    pub fn to_css_string(&self) -> String {
        match self {
            TextTransformValue::None => "none".to_string(),
            TextTransformValue::Uppercase => "uppercase".to_string(),
            TextTransformValue::Lowercase => "lowercase".to_string(),
            TextTransformValue::Capitalize => "capitalize".to_string(),
            TextTransformValue::FullWidth => "full-width".to_string(),
            TextTransformValue::FullSizeKana => "full-size-kana".to_string(),
            TextTransformValue::MathAuto => "math-auto".to_string(),
            TextTransformValue::Combined {
                case,
                full_width,
                full_size_kana,
            } => {
                let mut parts: Vec<&str> = Vec::new();
                match case {
                    Some(CaseTransform::Uppercase) => parts.push("uppercase"),
                    Some(CaseTransform::Lowercase) => parts.push("lowercase"),
                    Some(CaseTransform::Capitalize) => parts.push("capitalize"),
                    None => {}
                }
                if *full_width {
                    parts.push("full-width");
                }
                if *full_size_kana {
                    parts.push("full-size-kana");
                }
                if parts.is_empty() {
                    "none".to_string()
                } else {
                    parts.join(" ")
                }
            }
        }
    }
}

/// CSS Text 3 §3.1 full-width：ASCII 可打印字符（U+0021–U+007E）映射到全角形式
/// （U+FF01–U+FF5E，偏移 +0xFEE0）；U+0020 空格 → 表意空格 U+3000（WPT
/// text-transform-fullwidth-009 assert 明言此映射）；其余字符不变。
/// driving: WPT css-text text-transform-fullwidth-001/009、multiple-001。
fn apply_full_width(text: &str) -> String {
    text.chars()
        .map(|c| {
            let u = c as u32;
            if (0x21..=0x7E).contains(&u) {
                char::from_u32(u + 0xFEE0).unwrap_or(c)
            } else if u == 0x20 {
                '\u{3000}'
            } else {
                c
            }
        })
        .collect()
}

/// CSS Text 3 §3.1 full-size-kana：小書き仮名（清音/濁音/半濁音/拗音の小書き）映射到
/// 普通仮名（ Hiragana + Katakana 小書き → 同音の普通形）。R4381 补齐 U+3095/3096
/// （ゕゖ）与 U+31F0–U+31FF 小書き拡張（ㇰ–ㇿ）。driving: WPT full-size-kana-005、
/// multiple-001。
fn apply_full_size_kana(text: &str) -> String {
    text.chars()
        .map(|c| {
            let m = match c {
                // Hiragana 小書き → 普通
                '\u{3041}' => Some('\u{3042}'), // ぁ→あ
                '\u{3043}' => Some('\u{3044}'), // ぃ→い
                '\u{3045}' => Some('\u{3046}'), // ぅ→う
                '\u{3047}' => Some('\u{3048}'), // ぇ→え
                '\u{3049}' => Some('\u{304A}'), // ぉ→お
                '\u{3063}' => Some('\u{3064}'), // っ→つ
                '\u{3083}' => Some('\u{3084}'), // ゃ→や
                '\u{3085}' => Some('\u{3086}'), // ゅ→ゆ
                '\u{3087}' => Some('\u{3088}'), // ょ→よ
                '\u{308E}' => Some('\u{308F}'), // ゎ→わ
                '\u{3095}' => Some('\u{304B}'), // ゕ→か
                '\u{3096}' => Some('\u{3051}'), // ゖ→け
                // Katakana 小書き → 普通
                '\u{30A1}' => Some('\u{30A2}'), // ァ→ア
                '\u{30A3}' => Some('\u{30A4}'), // ィ→イ
                '\u{30A5}' => Some('\u{30A6}'), // ゥ→ウ
                '\u{30A7}' => Some('\u{30A8}'), // ェ→エ
                '\u{30A9}' => Some('\u{30AA}'), // ォ→オ
                '\u{30C3}' => Some('\u{30C4}'), // ッ→ツ
                '\u{30E3}' => Some('\u{30E4}'), // ャ→ヤ
                '\u{30E5}' => Some('\u{30E6}'), // ュ→ユ
                '\u{30E7}' => Some('\u{30E8}'), // ョ→ヨ
                '\u{30EE}' => Some('\u{30EF}'), // ヮ→ワ
                '\u{30F5}' => Some('\u{30AB}'), // ヵ→カ
                '\u{30F6}' => Some('\u{30B1}'), // ヶ→ケ
                // Katakana 小書き拡張（Unicode Katakana Phonetic Extensions）
                '\u{31F0}' => Some('\u{30AF}'), // ㇰ→ク
                '\u{31F1}' => Some('\u{30B7}'), // ㇱ→シ
                '\u{31F2}' => Some('\u{30B9}'), // ㇲ→ス
                '\u{31F3}' => Some('\u{30C8}'), // ㇳ→ト
                '\u{31F4}' => Some('\u{30CC}'), // ㇴ→ヌ
                '\u{31F5}' => Some('\u{30CF}'), // ㇵ→ハ
                '\u{31F6}' => Some('\u{30D2}'), // ㇶ→ヒ
                '\u{31F7}' => Some('\u{30D5}'), // ㇷ→フ
                '\u{31F8}' => Some('\u{30D8}'), // ㇸ→ヘ
                '\u{31F9}' => Some('\u{30DB}'), // ㇹ→ホ
                '\u{31FA}' => Some('\u{30E0}'), // ㇺ→ム
                '\u{31FB}' => Some('\u{30E9}'), // ㇻ→ラ
                '\u{31FC}' => Some('\u{30EA}'), // ㇼ→リ
                '\u{31FD}' => Some('\u{30EB}'), // ㇽ→ル
                '\u{31FE}' => Some('\u{30EC}'), // ㇾ→レ
                '\u{31FF}' => Some('\u{30ED}'), // ㇿ→ロ
                _ => None,
            };
            m.unwrap_or(c)
        })
        .collect()
}

/// word-separator 字符判定（CSS Text 3 §8.1 word-spacing）。
///
/// word-spacing 应用于「word-separator characters」：space（U+0020）、no-break
/// space（U+00A0）等。ZW 渲染管线可达的分隔符为 U+0020 与 U+00A0（其余
/// U+1361/U+10100/U+10101/U+1039F/U+1091F 为埃塞俄比亚/罕见标点，布局不产词界）。
pub fn is_word_separator(ch: char) -> bool {
    ch == ' ' || ch == '\u{00A0}'
}

/// CSS white-space 值。
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum WhiteSpaceValue {
    /// normal。
    Normal,
    /// pre。
    Pre,
    /// nowrap。
    Nowrap,
    /// pre-wrap。
    PreWrap,
    /// pre-line。
    PreLine,
    /// break-spaces。
    BreakSpaces,
}

/// CSS white-space-collapse 值（css-text-4 §white-space-collapse）。
/// https://drafts.csswg.org/css-text-4/#white-space-collapse
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum WhiteSpaceCollapseValue {
    /// collapse。
    Collapse,
    /// preserve。
    Preserve,
    /// preserve-breaks。
    PreserveBreaks,
    /// preserve-spaces。
    PreserveSpaces,
    /// break-spaces。
    BreakSpaces,
    /// discard。
    Discard,
}

/// CSS text-wrap-mode 值（css-text-4 §text-wrap-mode）。Copy：简写展开双槽
/// 落位 + legacy 像重派生（k38371）按值复用（TextWrapShorthandValue Copy 面）。
/// https://drafts.csswg.org/css-text-4/#text-wrap-mode
#[derive(Debug, Clone, Copy, PartialEq, Hash)]
pub enum TextWrapModeValue {
    /// wrap。
    Wrap,
    /// nowrap。
    Nowrap,
}

/// CSS text-wrap-style 值（css-text-4 §text-wrap-style：`auto | balance |
/// pretty | stable`；初值 auto）。刀 k38371（wptfyi-css K-C）。
/// https://drafts.csswg.org/css-text-4/#text-wrap-style
#[derive(Debug, Clone, Copy, PartialEq, Hash)]
pub enum TextWrapStyleValue {
    /// auto（初值）。
    Auto,
    /// balance。
    Balance,
    /// pretty。
    Pretty,
    /// stable。
    Stable,
}

/// text-wrap 简写解析产物（css-text-4 §text-wrap-property：
/// `<'text-wrap-mode'> || <'text-wrap-style'>`——`||` 两族各至多一次；
/// style 的 auto 在组合语境仍是 style 分量，序列化时按初值省略）。
/// https://drafts.csswg.org/css-text-4/#text-wrap-property
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextWrapShorthandValue {
    /// mode 分量。
    pub mode: TextWrapModeValue,
    /// style 分量。
    pub style: TextWrapStyleValue,
}

/// CSS white-space-trim 值（css-text-4 §white-space-trim：`none |
/// [ discard-before || discard-after || discard-inner ]`——`||` 各分量
/// 至多一次、序无关，canonical 序 before/after/inner）。
/// https://drafts.csswg.org/css-text-4/#white-space-trim
#[derive(Debug, Clone, PartialEq, Default, Hash)]
pub struct WhiteSpaceTrimValue {
    /// discard-before。
    pub before: bool,
    /// discard-after。
    pub after: bool,
    /// discard-inner。
    pub inner: bool,
}

impl WhiteSpaceTrimValue {
    /// `none`（全空分量）。
    pub fn is_none(&self) -> bool {
        !self.before && !self.after && !self.inner
    }
}

/// white-space 简写解析产物（css-text-4 §white-space-property：
/// `<legacy 单关键字> | <'white-space-collapse'> || <'text-wrap-mode'> ||
/// <'white-space-trim'>`；legacy 形折算为组件分量——trim 恒 none）。
/// https://drafts.csswg.org/css-text-4/#propdef-white-space
#[derive(Debug, Clone, PartialEq)]
pub struct WhiteSpaceShorthandValue {
    /// collapse 分量。
    pub collapse: WhiteSpaceCollapseValue,
    /// wrap 分量。
    pub wrap: TextWrapModeValue,
    /// trim 分量（简写内不接受 `none` 关键字，缺省＝全空）。
    pub trim: WhiteSpaceTrimValue,
}

/// CSS text-overflow 值。
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum TextOverflowValue {
    /// clip。
    Clip,
    /// ellipsis。
    Ellipsis,
    /// 自定义字符串。
    String(String),
}

/// CSS transform-box 值（CSS Transforms 1 §transform-box）。
///
/// 定 transform/transform-origin 百分比与关键字的参考框：
/// - ContentBox：CSS 盒 content box（SVG 元素上 = fill-box，CSS Transforms 1：SVG layout boxes 无 padding）。
/// - BorderBox：CSS 盒 border box（SVG 元素上 = stroke-box 别名）。
/// - FillBox：SVG object bounding box（几何并集，不含 stroke）。
/// - StrokeBox：SVG stroke bounding box（bbox 外扩 stroke 一半宽）。
/// - ViewBox：最近 svg 祖先的 viewport/viewBox 坐标系原点。
#[derive(Debug, Clone, Copy, PartialEq, Hash)]
pub enum TransformBoxValue {
    /// content-box。
    ContentBox,
    /// border-box。
    BorderBox,
    /// fill-box。
    FillBox,
    /// stroke-box。
    StrokeBox,
    /// view-box。
    ViewBox,
}

/// `offset-rotate` 属性值（CSS Motion Path L1 §offset-rotate，非继承；初始 auto）。
/// 角度分量存 deg（正 = 顺时针，与 transform rotate 同向）。
/// https://drafts.fxtf.org/motion-1/#OffsetRotateValue
#[derive(Debug, Clone, PartialEq)]
pub enum OffsetRotateValue {
    /// auto — 渲染时取路径切线方向（计算值串 "auto"）。
    Auto,
    /// reverse — 切线方向 + 180°（计算值串 "reverse"）。
    Reverse,
    /// 固定角度（`<angle>`，deg）。
    Angle(f64),
    /// `auto <angle>` — 切线方向再加偏移角（deg）。
    AutoAngle(f64),
    /// `reverse <angle>` 复合形（刀 MOTION-1；css-motion-1 §offset-rotate
    /// `[auto || reverse] <angle>`）——gCS 回显按浏览器口径折叠为规范 auto 形
    /// `auto (N+180)deg`（WPT 语料 block10-12 at(0)/at(1) 端点实证）。
    ReverseAngle(f64),
    /// 作者原文回显形（刀 MOTION-1）——`||` 乱序复合（`100grad auto`）、calc()
    /// 角（`auto calc(...)`）、非 deg 单位（`6rad`）等计算值序列化保原文的形态
    ///（WPT 端点 echo 语料钉：插值中点仍走 deg 规范形，仅端点 verbatim）。
    Verbatim(Box<str>),
}

// rustc 1.99 移除浮点 Hash（NaN ≠ NaN / -0.0 == 0.0 违反契约）——Debug 串哈希：
// 确定性（shortest-roundtrip 跨运行稳定）含变体名与载荷文本；NaN 载荷并桶仅
// 影响 memo 命中率（非法 CSS 值），不产正确性问题。
impl std::hash::Hash for OffsetRotateValue {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        std::hash::Hash::hash(&format!("{self:?}"), state);
    }
}

/// `offset-position` 属性值（CSS Motion Path L1 §offset-position，非继承；初始
/// normal）。<position> 分量与 transform-origin 同构（% 保留渲染期）。
/// https://drafts.fxtf.org/motion-1/#OffsetPositionValue
#[derive(Debug, Clone, PartialEq)]
pub enum OffsetPositionValue {
    /// normal — 默认定位行为（spec 初始，计算值串 "normal"）。
    Normal,
    /// auto — 静态位置由 offset-anchor 决定（计算值串 "auto"）。
    Auto,
    /// `<position>` 对（css-shapes-3 §position，含 edge-offset/calc 形）。
    Position(LengthValue, LengthValue),
}

// rustc 1.99 移除浮点 Hash（NaN ≠ NaN / -0.0 == 0.0 违反契约）——Debug 串哈希：
// 确定性（shortest-roundtrip 跨运行稳定）含变体名与载荷文本；NaN 载荷并桶仅
// 影响 memo 命中率（非法 CSS 值），不产正确性问题。
impl std::hash::Hash for OffsetPositionValue {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        std::hash::Hash::hash(&format!("{self:?}"), state);
    }
}

/// CSS word-break 值。
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum WordBreakValue {
    /// normal。
    Normal,
    /// break-all。
    BreakAll,
    /// keep-all。
    KeepAll,
    /// manual（css-text-4 ED：仅软换机会处断行——与 normal 同语义基线）。
    /// <https://drafts.csswg.org/css-text-4/#word-break-property>
    Manual,
    /// auto-phrase（css-text-4 ED：词组级自动断行；变换执行未实现，行为同
    /// normal——FIXME: 词组断行）。
    AutoPhrase,
    /// break-word。
    BreakWord,
}

/// CSS word-space-transform 值（css-text-4 ED）——
/// `none | [ space | ideographic-space ] || auto-phrase`；auto-phrase 独形
/// 非法（页 oracle：invalid "auto-phrase" 拒）。布尔位 = auto-phrase 组合。
/// <https://drafts.csswg.org/css-text-4/#word-space-transform-property>
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WordSpaceTransformValue {
    /// none。
    None,
    /// space（true = 组合 auto-phrase）。
    Space(bool),
    /// ideographic-space（true = 组合 auto-phrase）。
    IdeographicSpace(bool),
}

/// CSS wrap-inside 值（css-text-4 ED 行内逐行断开控制）。
///
/// 文法 `auto | avoid`（页 oracle：wrap-inside-valid/invalid——旧 ED 关键字
/// avoid-line/-flex/-page/-column/-region、wrap/nowrap、组合形整拒）。
/// 初值 `auto`，不继承（页 oracle computed.html assert_not_inherited）。
/// <https://drafts.csswg.org/css-text-4/#wrap-inside>
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WrapInsideValue {
    /// auto：按常规断行规则逐行断开（初值）。
    Auto,
    /// avoid：避免行内逐行断开。
    Avoid,
}

/// hanging-punctuation 组合成员单 token（CSS Text 3 §5）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HangingPunctToken {
    /// first：行首标点悬挂。
    First,
    /// force-end：行尾标点强制悬挂。
    ForceEnd,
    /// allow-end：行尾标点允许悬挂。
    AllowEnd,
    /// last：行尾标点悬挂。
    Last,
}

/// CSS hanging-punctuation 值（CSS Text 3 §5 悬挂标点）。
///
/// 文法 `none | [ first || [ force-end | allow-end ] || last ]`——`||` 组合
/// **任意声明序**合法、各族至多一次、none 独占（页 oracle invalid 矩阵）。
/// 存形保声明 token 序：valid 页对 `allow-end first` 等乱序形按**声明序回显**
/// 断言（test_valid_value 无显式 expected 时 expected＝输入串，canonical
/// 文法序重排会 P2F），不做文法序折叠。初值 `none`，继承
///（inheritance.html assert_inherited oracle）。
/// <https://www.w3.org/TR/css-text-3/#propdef-hanging-punctuation>
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HangingPunctuationValue {
    /// none：禁用悬挂标点（初值）。
    None,
    /// 组合 token 序列（声明序，各族至多一次——解析期保证）。
    Tokens(Vec<HangingPunctToken>),
}

// rustc 1.99 移除浮点 Hash（NaN ≠ NaN / -0.0 == 0.0 违反契约）——Debug 串哈希：
// 确定性（shortest-roundtrip 跨运行稳定）含变体名与载荷文本；NaN 载荷并桶仅
// 影响 memo 命中率（非法 CSS 值），不产正确性问题。
impl std::hash::Hash for HangingPunctuationValue {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        std::hash::Hash::hash(&format!("{self:?}"), state);
    }
}

/// text-fit 缩放分量（css-text-5 ED：grow | shrink）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TextFitScale {
    /// grow：拉伸填充。
    Grow,
    /// shrink：收缩适配。
    Shrink,
}

/// text-fit 对齐分量（css-text-5 ED：consistent | per-line | per-line-all）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TextFitAlign {
    /// consistent：初值分量——computed 串化省略（页 oracle
    /// computed.html「grow consistent」→「grow」）。
    Consistent,
    /// per-line：逐行适配。
    PerLine,
    /// per-line-all：全行适配。
    PerLineAll,
}

/// CSS text-fit 值（css-text-5 ED §text-fit-property）。
///
/// 文法 `none | [ grow | shrink ] [ consistent | per-line | per-line-all ]?
/// [<percentage [0,∞]>]?`——**序贯**文法（scale 前置必需、align 中置、
/// percent 后置；页 oracle invalid「grow 150% consistent」percent 先序拒、
/// 「consistent 100%」缺 scale 拒、「grow consistent 1.0」裸 number 拒）。
/// 初值 `none`，继承（inheritance.html assert_inherited oracle）。
/// <https://drafts.csswg.org/css-text-5/#text-fit-property>
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextFitValue {
    /// 缩放分量（`none` 形下 None）。
    pub scale: Option<TextFitScale>,
    /// 对齐分量。
    pub align: Option<TextFitAlign>,
    /// 百分比分量（`<percentage [0,∞]>`）。
    pub percent: Option<f64>,
}

// rustc 1.99 移除浮点 Hash（NaN ≠ NaN / -0.0 == 0.0 违反契约）——Debug 串哈希：
// 确定性（shortest-roundtrip 跨运行稳定）含变体名与载荷文本；NaN 载荷并桶仅
// 影响 memo 命中率（非法 CSS 值），不产正确性问题。
impl std::hash::Hash for TextFitValue {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        std::hash::Hash::hash(&format!("{self:?}"), state);
    }
}

impl TextFitValue {
    /// 初值 none（scale/align/percent 全缺省）。
    pub const NONE: Self = Self {
        scale: None,
        align: None,
        percent: None,
    };
}

/// CSS text-justify 值（CSS Text 4 §6 文本两端对齐方法）。
///
/// https://drafts.csswg.org/css-text-4/#propdef-text-justify
/// 全离散（非动画属性），初值 `auto`，继承。
#[derive(Debug, Clone, Copy, PartialEq, Hash)]
pub enum TextJustifyValue {
    /// auto：实现选择对齐方法。
    Auto,
    /// none：禁用两端对齐（内容以起点对齐呈现）。
    None,
    /// inter-word：仅调词间空格。
    InterWord,
    /// inter-character：调字间间距（CJK 形）。
    InterCharacter,
    /// distribute：inter-character 的旧式别名（IE legacy）。
    Distribute,
}

/// CSS hyphenate-limit-chars 值（CSS Text 4 §5.4 断字字符数下限）。
///
/// https://drafts.csswg.org/css-text-4/#propdef-hyphenate-limit-chars
/// 语法 `none | auto | [ auto | <integer> ]{1,3}`；槽形依序为 [min, pre,
/// post]，Vec 长度＝声明槽数（缺失槽 absent 不存，语义与 auto 槽分立——
/// Chrome oracle：声明 `5` gCS=`5` 而槽内 auto 恒回显）。**可插值**（等长
/// 端点槽级：auto↔auto 直通、integer↔integer 逐位线性 lerp，css-text-4 与
/// web-animations 插值语料 oracle；跨槽 auto↔integer＝离散）；none|auto
/// 整值混对＝离散。初值 `auto`，继承。
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum HyphenateLimitCharsValue {
    /// auto：实现定义下限。
    Auto,
    /// 槽形声明序列（None=auto 槽、Some=integer 槽；缺失槽不入列；串化
    /// canonical 形见 [`hyphenate_limit_slots_to_css`]）。
    Integers(Vec<Option<i64>>),
}

/// hyphenate-limit-chars 槽串化（CSS Text 4 §5.4 computed canonical 形，
/// WPT computed.html 11 行＋插值语料 24 点合勘定谳）：声明形回显，**右向
/// 左迭代去重相邻相同槽、遇不同即停**（`auto auto auto`→`auto`、
/// `auto 2 2`→`auto 2`、`auto 2 auto`→全保留 None≠Some、`-1 -1 -2`→全
/// 保留停于槽 3）。gCS 臂与插值 strict 臂共用单一真相源。
pub fn hyphenate_limit_slots_to_css(slots: &[Option<i64>]) -> String {
    let mut end = slots.len();
    while end > 1 && slots[end - 1] == slots[end - 2] {
        end -= 1;
    }
    slots[..end]
        .iter()
        .map(|s| match s {
            None => "auto".to_string(),
            Some(v) => v.to_string(),
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// CSS hyphenate-character 值（CSS Text 4 §5.5 断字连字符字符）。
///
/// https://drafts.csswg.org/css-text-4/#propdef-hyphenate-character
/// 语法 `auto | <string>`；离散（非动画属性），初值 `auto`，继承。
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum HyphenateCharacterValue {
    /// auto：U+2010 HYPHEN（实现默认连字符）。
    Auto,
    /// <string>：指定断字处呈现的字符串。
    Str(String),
}

/// text-autospace 关键字形（css-text-4 §8：normal | no-autospace | auto）。
/// 与组件形（[`TextAutospaceValue`] 的组件位）互斥——关键字与组件混用整拒。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextAutospaceKeyword {
    /// normal：ideograph-alpha + ideograph-numeric 全启（css-text-4 初值）。
    Normal,
    /// no-autospace：关闭自动间距。
    NoAutospace,
    /// auto：实现定义，按 normal 处理。
    Auto,
}

/// text-autospace 插入模式关键字（css-text-4 §8 `<autospace> || insert|replace`）：
/// insert＝在无间距边界插入，replace＝替换既有间距；两者互斥（`||` 单项组）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextAutospaceInsert {
    /// insert：无间距边界插入间距。
    Insert,
    /// replace：替换既有间距。
    Replace,
}

/// CSS text-autospace 值（CSS Text 4 §8 自动间距）。
///
/// 文法 `normal | no-autospace | auto | <autospace> || [insert | replace]`、
/// `<autospace> = [ ideograph-alpha || ideograph-numeric || punctuation ]`——
/// 组件位（k38368 刀存形扩 punctuation/insert 面，此前五枚举无 punctuation/
/// insert 槽＝parsing 语料 69F 根因）各族至多一次；关键字形与组件形互斥。
/// 序列化 canonical 序＝组件 alpha→numeric→punctuation、插入关键字殿后
/// （[`crate::property::serialize_text_autospace`] 单源）。
///
/// 在表意文字（CJK Han）与字母/数字的类别边界插入 0.125em 间距。
/// 初值 `keyword = Normal`（css-text-4 §8 Initial: normal，k38368 定谳翻转——
/// 此前 NoAutospace 保守形，页 oracle `initial`→`"normal"`）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextAutospaceValue {
    /// 关键字形（None＝组件形）。
    pub keyword: Option<TextAutospaceKeyword>,
    /// ideograph-alpha：表意文字与字母间插入间距。
    pub ideograph_alpha: bool,
    /// ideograph-numeric：表意文字与数字间插入间距。
    pub ideograph_numeric: bool,
    /// punctuation：相邻标点调整（FIXME: 布局臂未实现——`char_autospace_category`
    /// Other 类不产间距，语料仅文法/串化面；补臂时扩 [`char_autospace_category`]）。
    pub punctuation: bool,
    /// 插入模式（None＝未声明）。
    pub insert: Option<TextAutospaceInsert>,
}

// rustc 1.99 移除浮点 Hash（NaN ≠ NaN / -0.0 == 0.0 违反契约）——Debug 串哈希：
// 确定性（shortest-roundtrip 跨运行稳定）含变体名与载荷文本；NaN 载荷并桶仅
// 影响 memo 命中率（非法 CSS 值），不产正确性问题。
impl std::hash::Hash for TextAutospaceValue {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        std::hash::Hash::hash(&format!("{self:?}"), state);
    }
}

impl Default for TextAutospaceValue {
    fn default() -> Self {
        Self {
            keyword: Some(TextAutospaceKeyword::Normal),
            ideograph_alpha: false,
            ideograph_numeric: false,
            punctuation: false,
            insert: None,
        }
    }
}

impl TextAutospaceValue {
    /// 关键字形构造器（normal）。
    pub const fn normal() -> Self {
        Self {
            keyword: Some(TextAutospaceKeyword::Normal),
            ideograph_alpha: false,
            ideograph_numeric: false,
            punctuation: false,
            insert: None,
        }
    }

    /// 关键字形构造器（auto，按 normal 处理）。
    pub const fn auto() -> Self {
        Self {
            keyword: Some(TextAutospaceKeyword::Auto),
            ideograph_alpha: false,
            ideograph_numeric: false,
            punctuation: false,
            insert: None,
        }
    }

    /// 关键字形构造器（no-autospace，关闭自动间距）。
    pub const fn no_autospace() -> Self {
        Self {
            keyword: Some(TextAutospaceKeyword::NoAutospace),
            ideograph_alpha: false,
            ideograph_numeric: false,
            punctuation: false,
            insert: None,
        }
    }

    /// ideograph-alpha 规则是否生效（关键字 normal/auto 或组件位声明）。
    pub fn ideograph_alpha_active(&self) -> bool {
        match self.keyword {
            Some(TextAutospaceKeyword::Normal | TextAutospaceKeyword::Auto) => true,
            Some(TextAutospaceKeyword::NoAutospace) => false,
            None => self.ideograph_alpha,
        }
    }

    /// ideograph-numeric 规则是否生效（关键字 normal/auto 或组件位声明）。
    pub fn ideograph_numeric_active(&self) -> bool {
        match self.keyword {
            Some(TextAutospaceKeyword::Normal | TextAutospaceKeyword::Auto) => true,
            Some(TextAutospaceKeyword::NoAutospace) => false,
            None => self.ideograph_numeric,
        }
    }
}

/// text-autospace-size 值（css-text-4 §8：`<number>`，负值合法）。
/// 声明形存数值＋原始 calc 形（specified 串化保 calc 壳折 6 位小数——
/// 页 oracle `calc(1 / 7)`→`"calc(0.142857)"`；computed 通道解算裸数
/// `calc(1 / 4)`→`"0.25"`，双通道分立）。初值 0.125（页 oracle `initial`
/// →`"0.125"`；0.125em ＝ 自动间距缺省步长）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextAutospaceSizeValue {
    /// 解算数值（calc 壳折算后的 f64）。
    pub value: f64,
    /// 声明形是否 calc 数学形（specified 串化保壳折值；None＝裸数值声明）。
    pub is_calc: bool,
}

// rustc 1.99 移除浮点 Hash（NaN ≠ NaN / -0.0 == 0.0 违反契约）——Debug 串哈希：
// 确定性（shortest-roundtrip 跨运行稳定）含变体名与载荷文本；NaN 载荷并桶仅
// 影响 memo 命中率（非法 CSS 值），不产正确性问题。
impl std::hash::Hash for TextAutospaceSizeValue {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        std::hash::Hash::hash(&format!("{self:?}"), state);
    }
}

impl Default for TextAutospaceSizeValue {
    fn default() -> Self {
        Self {
            value: 0.125,
            is_calc: false,
        }
    }
}

/// text-spacing-trim 关键字（css-text-4 §9.3，k38370 刀）。
///
/// 文法 `normal | auto | space-all | space-first | trim-both | trim-start |
/// trim-end | trim-all`——单关键字（组合形整拒），初值 `Normal`。
///
/// https://drafts.csswg.org/css-text-4/#propdef-text-spacing-trim
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub enum TextSpacingTrimValue {
    /// normal：不修剪（css-text-4 Initial）。
    #[default]
    Normal,
    /// auto：实现定义，按 normal 处理。
    Auto,
    /// space-all：全角标点不修剪。
    SpaceAll,
    /// space-first：行首全角标点保留半宽。
    SpaceFirst,
    /// trim-both：行首行尾全角标点修剪。
    TrimBoth,
    /// trim-start：仅行首修剪。
    TrimStart,
    /// trim-end：仅行尾修剪。
    TrimEnd,
    /// trim-all：相邻全角标点全修剪。
    TrimAll,
}

/// text-spacing 简写解析产物（css-text-4 §9.4，k38370 刀）。
///
/// 简写状态可由 (text-spacing-trim, text-autospace) 双长手槽完整表达——
/// `none`↔(SpaceAll, NoAutospace)、`auto`↔(Auto, Normal)、both-normal↔
/// (Normal, Normal)。
///
/// https://drafts.csswg.org/css-text-4/#propdef-text-spacing
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextSpacingShorthandValue {
    /// text-spacing-trim 分量。
    pub trim: TextSpacingTrimValue,
    /// text-autospace 分量。
    pub autospace: TextAutospaceValue,
}

/// text-indent 值（css-text-3 §text-indent：`<length-percentage> && hanging?
/// && each-line?`——`&&` 分量任意序、关键字各至多一次）。k38364 插值刀存形
/// 扩关键字槽（此前 `TextIndent(LengthValue)` 写面剥关键字丢弃，computed 槽
/// 无关键字＝插值页关键字面全灭根因）。
#[derive(Debug, Clone, PartialEq)]
pub struct TextIndentValue {
    /// 长度分量。
    pub length: LengthValue,
    /// `hanging`（悬挂缩进：块首行向外悬挂）。
    pub hanging: bool,
    /// `each-line`（每个强制断行后的首行同样缩进）。
    pub each_line: bool,
}

// rustc 1.99 移除浮点 Hash（NaN ≠ NaN / -0.0 == 0.0 违反契约）——Debug 串哈希：
// 确定性（shortest-roundtrip 跨运行稳定）含变体名与载荷文本；NaN 载荷并桶仅
// 影响 memo 命中率（非法 CSS 值），不产正确性问题。
impl std::hash::Hash for TextIndentValue {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        std::hash::Hash::hash(&format!("{self:?}"), state);
    }
}

impl Default for TextIndentValue {
    fn default() -> Self {
        Self {
            length: LengthValue::Px(0.0),
            hanging: false,
            each_line: false,
        }
    }
}

impl TextIndentValue {
    /// 关键字 canonical 尾缀（串化序 `hanging` 前 `each-line` 后——文法声明序；
    /// 插值页期望 `0 hanging` / `-15px hanging each-line` 锚）。
    pub fn keyword_suffix(&self) -> String {
        match (self.hanging, self.each_line) {
            (true, true) => " hanging each-line".to_string(),
            (true, false) => " hanging".to_string(),
            (false, true) => " each-line".to_string(),
            (false, false) => String::new(),
        }
    }
}

/// CSS line-break 值（CSS Text 3 §5.3）。
///
/// `Anywhere` 在每个排版字符处创建换行机会（覆盖 GL/JW/ZJW 禁则），
/// 近似 `word-break: break-all` 但更强。其余值（strict/loose/normal/auto）
/// 涉及 CJK 标点/小假名等规则，当前解析但按默认（normal）行为处理。
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum LineBreakValue {
    /// auto（依 locale，等价 normal）。
    Auto,
    /// loose。
    Loose,
    /// normal（默认）。
    Normal,
    /// strict。
    Strict,
    /// anywhere。
    Anywhere,
}

/// CSS writing-mode 值。
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum WritingModeValue {
    /// horizontal-tb。
    HorizontalTb,
    /// vertical-rl（R1785：`sideways-rl` 在 parse 时规范化为此值——block-flow 方向等价，
    /// 仅 glyph rotation 不同；paint-side 字形旋转独立关注，未实现）。
    VerticalRl,
    /// vertical-lr（R1785：`sideways-lr` 在 parse 时规范化为此值，同上）。
    VerticalLr,
}

impl WritingModeValue {
    /// 是否为垂直块流（vertical-rl/lr）。R1785：sideways-* 在 parse 时已规范化为 vertical，
    /// 故此处无需单独区分。
    pub fn is_vertical_block_flow(&self) -> bool {
        matches!(self, WritingModeValue::VerticalRl | WritingModeValue::VerticalLr)
    }

    /// 块流是否右到左（vertical-rl）。
    pub fn is_block_flow_rl(&self) -> bool {
        matches!(self, WritingModeValue::VerticalRl)
    }
}

/// CSS table-layout 值。
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum TableLayoutValue {
    /// auto（默认值）— 自动表格布局。
    Auto,
    /// fixed — 固定表格布局。
    Fixed,
}

/// CSS caption-side 值。
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum CaptionSideValue {
    /// top（默认值）— 标题在表格上方。
    Top,
    /// bottom — 标题在表格下方。
    Bottom,
}

/// CSS border-collapse 值。
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum BorderCollapseValue {
    /// separate（默认值）— 分离边框模型。
    Separate,
    /// collapse — 合并边框模型。
    Collapse,
}

/// CSS resize 值。
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum ResizeValue {
    /// none（默认值）— 不可调整大小。
    None,
    /// both — 水平和垂直均可调整。
    Both,
    /// horizontal — 仅水平。
    Horizontal,
    /// vertical — 仅垂直。
    Vertical,
    /// block — 块方向。
    Block,
    /// inline — 行内方向。
    Inline,
}

/// CSS margin-trim 值（css-box-4 §margin-trim，四向 flag；镜像 css-parser 的定义）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub struct MarginTrimValue {
    /// 裁剪块首边距（首子 margin-block-start）。
    pub block_start: bool,
    /// 裁剪块末边距（末子 margin-block-end）。
    pub block_end: bool,
    /// 裁剪行内首边距。
    pub inline_start: bool,
    /// 裁剪行内末边距。
    pub inline_end: bool,
}

impl MarginTrimValue {
    /// 全 false（`none`，默认）。
    pub const NONE: Self = Self {
        block_start: false,
        block_end: false,
        inline_start: false,
        inline_end: false,
    };
}

/// CSS page-break 属性值。
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum PageBreakValue {
    /// auto（默认值）。
    Auto,
    /// always。
    Always,
    /// avoid。
    Avoid,
    /// left。
    Left,
    /// right。
    Right,
}

/// CSS box-decoration-break 属性值。
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum BoxDecorationBreakValue {
    /// slice（默认值）。
    Slice,
    /// clone。
    Clone,
}

/// CSS image-rendering 属性值。
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum ImageRenderingValue {
    /// auto（默认值）。
    Auto,
    /// smooth。
    Smooth,
    /// high-quality。
    HighQuality,
    /// pixelated。
    Pixelated,
    /// crisp-edges。
    CrispEdges,
}

/// CSS math-style 属性值（MathML Core / CSS Math 4）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MathStyleValue {
    /// normal。
    Normal,
    /// compact（初始）。
    Compact,
}

/// CSS scroll-behavior 属性值（CSSOM View §scroll-behavior）。
/// <https://drafts.csswg.org/cssom-view-1/#scroll-behavior>
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ScrollBehaviorValue {
    /// auto（初始值；实际行为 instant）。
    Auto,
    /// smooth。
    Smooth,
}

/// CSS isolation 属性值。
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum IsolationValue {
    /// auto（默认值）。
    Auto,
    /// isolate。
    Isolate,
}

/// CSS overlay 属性值（CSS Position 4）——top layer 成员标记。
/// https://drafts.csswg.org/css-position-4/#overlay
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum OverlayValue {
    /// none（初始值——不在 top layer）。
    None,
    /// auto（UA 规则/作者声明授予 top layer 成员资格）。
    Auto,
}

/// CSS break-inside 属性值。
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum BreakInsideValue {
    /// auto（默认值）。
    Auto,
    /// avoid。
    Avoid,
    /// avoid-page。
    AvoidPage,
    /// avoid-column。
    AvoidColumn,
    /// avoid-region（css-break-3 §break-between-and-inside；WPT css-typed-om
    /// break 页 break-inside 合法值面）。
    AvoidRegion,
}

/// CSS break-before / break-after 属性值。
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum BreakValue {
    /// auto（默认值）。
    Auto,
    /// avoid。
    Avoid,
    /// column。
    Column,
    /// page。
    Page,
    /// avoid-page。
    AvoidPage,
    /// avoid-column。
    AvoidColumn,
    /// region（css-break-3 §break-between；WPT css-typed-om break 页）。
    Region,
    /// left（css-break-3 §break-between；WPT css-typed-om break 页）。
    Left,
    /// right（css-break-3 §break-between）。
    Right,
    /// recto（css-break-3 §break-between）。
    Recto,
    /// verso（css-break-3 §break-between）。
    Verso,
}

/// CSS column-rule-width 属性值。
#[derive(Debug, Clone, PartialEq)]
pub enum ColumnRuleWidthComputedValue {
    /// medium（默认值）。
    Medium,
    /// thin。
    Thin,
    /// thick。
    Thick,
    /// 长度值。
    Length(LengthValue),
}

/// CSS column-rule-style 属性值。
#[derive(Debug, Clone, PartialEq)]
pub enum ColumnRuleStyleComputedValue {
    /// none（默认值）。
    None,
    /// hidden。
    Hidden,
    /// dotted。
    Dotted,
    /// dashed。
    Dashed,
    /// solid。
    Solid,
    /// double。
    Double,
    /// groove。
    Groove,
    /// ridge。
    Ridge,
    /// inset。
    Inset,
    /// outset。
    Outset,
}

/// CSS contain 属性计算值。
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum ContainComputedValue {
    /// none（默认值）。
    None,
    /// strict — 等价于 size + layout + paint + style（CSS Containment §2）。
    Strict,
    /// content — 等价于 layout + paint + style（不含 size）。
    Content,
    /// size。
    Size,
    /// layout。
    Layout,
    /// style。
    Style,
    /// paint。
    Paint,
    /// inline-size（CSS Containment 3：仅内联轴 size containment）。
    InlineSize,
    /// 多个值的位掩码组合。
    Custom(u8),
}

/// contain 属性的位标志常量。
impl ContainComputedValue {
    /// size 标志位。
    pub const FLAG_SIZE: u8 = 0x01;
    /// layout 标志位。
    pub const FLAG_LAYOUT: u8 = 0x02;
    /// style 标志位。
    pub const FLAG_STYLE: u8 = 0x04;
    /// paint 标志位。
    pub const FLAG_PAINT: u8 = 0x08;
    /// inline-size 标志位（CSS Containment 3）。
    pub const FLAG_INLINE_SIZE: u8 = 0x10;

    /// 是否启用 size containment（`Size` / `Strict` / `Custom` 含 FLAG_SIZE）。
    /// `contain: size` 使元素尺寸独立于内容——auto 尺寸解析为 0（content 不贡献 size，
    /// 仍 render/overflow）。CSS Containment §2：`strict` = size+layout+paint+style（**含** size）；
    /// `content` = layout+paint+style（**不含** size）。R2299 纠正历史倒置（旧 impl 误把 strict/content
    /// 对 size 的归属弄反）。driving: WPT css-contain contain-size-* / contain-strict-* / contain-content-*。
    pub fn has_size(&self) -> bool {
        match self {
            ContainComputedValue::Size | ContainComputedValue::Strict => true,
            ContainComputedValue::Custom(flags) => (flags & Self::FLAG_SIZE) != 0,
            _ => false,
        }
    }

    /// 是否启用 inline-size containment（`InlineSize` / `Custom` 含 FLAG_INLINE_SIZE，
    /// CSS Containment 3：仅内联轴抑制 content-based 尺寸）。
    pub fn has_inline_size(&self) -> bool {
        match self {
            ContainComputedValue::InlineSize => true,
            ContainComputedValue::Custom(flags) => (flags & Self::FLAG_INLINE_SIZE) != 0,
            _ => false,
        }
    }

    /// 是否启用 layout containment（`Layout` / `Strict` / `Content` / `Custom` 含 FLAG_LAYOUT）。
    /// CSS Containment §3：layout containment 使元素建立独立格式化上下文（BFC）——隔离浮动
    ///（祖先 float 不侵入、内部 float 不溢出）+ 阻止与后代的 margin 折叠，并成为 abspos 后代
    /// 的包含块。`strict`=size+layout+paint+style、`content`=layout+paint+style 均含 layout。
    pub fn has_layout(&self) -> bool {
        match self {
            ContainComputedValue::Layout | ContainComputedValue::Strict | ContainComputedValue::Content => true,
            ContainComputedValue::Custom(flags) => (flags & Self::FLAG_LAYOUT) != 0,
            _ => false,
        }
    }

    /// 是否启用 paint containment（`Paint` / `Strict` / `Content` / `Custom` 含 FLAG_PAINT）。
    /// CSS Containment §4：paint containment 同样建立独立格式化上下文（BFC，与 layout containment
    /// 同族的 BFC 效果），并额外裁剪后代到元素的 paint box。本判定仅覆盖 BFC 部分（layout/paint
    /// 共享）；paint 裁剪是独立的 paint 层关注点。`strict`=size+layout+paint+style、
    /// `content`=layout+paint+style 均含 paint。
    pub fn has_paint(&self) -> bool {
        match self {
            ContainComputedValue::Paint | ContainComputedValue::Strict | ContainComputedValue::Content => true,
            ContainComputedValue::Custom(flags) => (flags & Self::FLAG_PAINT) != 0,
            _ => false,
        }
    }
}

/// CSS appearance 属性值。
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum AppearanceComputedValue {
    /// none（默认值）— 不使用平台原生样式。
    None,
    /// auto — 使用平台原生样式。
    Auto,
    /// button。
    Button,
    /// checkbox。
    Checkbox,
    /// listbox。
    Listbox,
    /// menulist。
    Menulist,
    /// menulist-button。
    MenulistButton,
    /// meter。
    Meter,
    /// progress-bar。
    ProgressBar,
    /// push-button。
    PushButton,
    /// radio。
    Radio,
    /// searchfield。
    Searchfield,
    /// slider-horizontal。
    SliderHorizontal,
    /// square-button。
    SquareButton,
    /// textarea。
    Textarea,
    /// textfield。
    Textfield,
    /// base-select（HTML § customizable select——select 元素 base appearance 关键字；
    /// 解析/supports/gCS echo 面，渲染按 auto 别名）。
    /// https://html.spec.whatwg.org/multipage/form-elements.html#the-select-element
    BaseSelect,
}

/// CSS accent-color 属性值。
#[derive(Debug, Clone, PartialEq)]
pub enum AccentColorComputedValue {
    /// auto（默认值）— 使用浏览器默认强调色。
    Auto,
    /// 指定颜色。
    Color(ColorValue),
}

// rustc 1.99 移除浮点 Hash（NaN ≠ NaN / -0.0 == 0.0 违反契约）——Debug 串哈希：
// 确定性（shortest-roundtrip 跨运行稳定）含变体名与载荷文本；NaN 载荷并桶仅
// 影响 memo 命中率（非法 CSS 值），不产正确性问题。
impl std::hash::Hash for AccentColorComputedValue {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        std::hash::Hash::hash(&format!("{self:?}"), state);
    }
}

/// CSS caret-color 属性值。
#[derive(Debug, Clone, PartialEq)]
pub enum CaretColorComputedValue {
    /// auto（默认值）— 使用当前 color 属性值。
    Auto,
    /// 指定颜色。
    Color(ColorValue),
    /// 两值形式（css-ui-4 §5.2.2）：第一值 = caret 本体色，
    /// 第二值 = caret-shape block 时被覆盖字符的文字色（auto = 不改写）。
    TwoValue(Box<CaretColorComputedValue>, Box<CaretColorComputedValue>),
}

// rustc 1.99 移除浮点 Hash（NaN ≠ NaN / -0.0 == 0.0 违反契约）——Debug 串哈希：
// 确定性（shortest-roundtrip 跨运行稳定）含变体名与载荷文本；NaN 载荷并桶仅
// 影响 memo 命中率（非法 CSS 值），不产正确性问题。
impl std::hash::Hash for CaretColorComputedValue {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        std::hash::Hash::hash(&format!("{self:?}"), state);
    }
}

/// CSS caret-shape 属性值（css-ui-4 §5.2.3）。
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum CaretShapeComputedValue {
    /// auto（默认值）— UA 自选（常规实现为 bar）。
    Auto,
    /// bar — 插入点处细竖条。
    Bar,
    /// block — 覆盖插入点后下一可见字符字元格的矩形。
    Block,
    /// underscore — 下一可见字符下方细横条。
    Underscore,
}

/// CSS mix-blend-mode 属性值。
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum MixBlendModeComputedValue {
    /// normal（默认值）。
    Normal,
    /// multiply。
    Multiply,
    /// screen。
    Screen,
    /// overlay。
    Overlay,
    /// darken。
    Darken,
    /// lighten。
    Lighten,
    /// color-dodge。
    ColorDodge,
    /// color-burn。
    ColorBurn,
    /// hard-light。
    HardLight,
    /// soft-light。
    SoftLight,
    /// difference。
    Difference,
    /// exclusion。
    Exclusion,
    /// hue。
    Hue,
    /// saturation。
    Saturation,
    /// color。
    Color,
    /// luminosity。
    Luminosity,
}

/// CSS scrollbar-width 属性值。
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum ScrollbarWidthComputedValue {
    /// auto（默认值）。
    Auto,
    /// thin。
    Thin,
    /// none。
    None,
}

/// CSS scrollbar-gutter 属性值。
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum ScrollbarGutterComputedValue {
    /// auto（默认值）。
    Auto,
    /// stable。
    Stable,
    /// stable both-edges。
    StableBothEdges,
}

/// CSS text-wrap 属性值。
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum TextWrapComputedValue {
    /// wrap（默认值）— 允许自动换行。
    Wrap,
    /// nowrap — 禁止自动换行。
    Nowrap,
    /// balance — 均衡换行。
    Balance,
    /// pretty — 优先美观换行。
    Pretty,
    /// stable — 稳定换行。
    Stable,
}

/// CSS hyphens 属性值。
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum HyphensComputedValue {
    /// none — 不使用连字符断词。
    None,
    /// manual — 手动断词（初始值；css-text-4 §hyphens-property）。
    /// <https://drafts.csswg.org/css-text-4/#hyphens-property>
    Manual,
    /// auto — 自动断词。
    Auto,
}

/// CSS line-clamp 属性值。
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum LineClampComputedValue {
    /// none（默认值）— 不限制行数。
    None,
    /// 限制为指定行数。
    Count(u32),
    // https://drafts.csswg.org/css-overflow-4/#line-clamp
    /// auto — 按 max-height/min-height/height 块尺寸约束截断（R3766）。
    Auto,
}

/// CSS scroll-marker-group 属性值（CSS Overflow 5）。
// https://drafts.csswg.org/css-overflow-5/#scroll-marker-group
#[derive(Debug, Clone, PartialEq, Default)]
pub enum ScrollMarkerGroupComputedValue {
    /// none（默认值）— 不生成组盒。
    #[default]
    None,
    /// before — 组盒置于滚动内容之前。
    Before,
    /// after — 组盒置于滚动内容之后。
    After,
}

/// R4257：`::scroll-marker-group` 伪样式载荷——Box 化（R3867 帧体量纪律：ComputedStyle
/// 内联增长会推破深嵌套页递归栈顶），`scroll_marker_group` 单指针字段承载
/// 位置（side）+ 伪样式（style）。
#[derive(Debug, Clone, PartialEq)]
pub struct ScrollMarkerGroupPseudo {
    /// before / after 滚动内容。
    pub side: ScrollMarkerGroupComputedValue,
    /// `::scroll-marker-group` 计算样式。
    pub style: Box<ComputedStyle>,
}

// rustc 1.99 移除浮点 Hash（NaN ≠ NaN / -0.0 == 0.0 违反契约）——Debug 串哈希：
// 确定性（shortest-roundtrip 跨运行稳定）含变体名与载荷文本；NaN 载荷并桶仅
// 影响 memo 命中率（非法 CSS 值），不产正确性问题。
impl std::hash::Hash for ScrollMarkerGroupPseudo {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        std::hash::Hash::hash(&format!("{self:?}"), state);
    }
}

/// R4262（CSS Overflow 5 §scroll-buttons）：`::scroll-button(<direction>)` per-direction
/// 伪样式载荷——Box 化单指针承载（R3867 同上）。
#[derive(Debug, Clone, PartialEq, Hash)]
pub struct ScrollButtonsPseudo {
    /// 已生成按钮（canonical 方向 + 该方向计算样式）。方向编码：
    /// 0=block-start 1=block-end 2=inline-start 3=inline-end。
    pub buttons: Vec<(u8, Box<ComputedStyle>)>,
}

/// `::scroll-button` 方向关键字 → canonical 槽位（R4262）。
/// flow/logical/physical 别名映射（horizontal-tb LTR 近似：left=inline-start、
/// right=inline-end、top/up=block-start、bottom/down=block-end）；`None` = `*` 通配。
pub fn scroll_button_arg_to_slot(arg: &str) -> Option<u8> {
    Some(match arg {
        "block-start" | "box-start" | "self-start" | "start" | "top" | "up" => 0,
        "block-end" | "box-end" | "self-end" | "end" | "bottom" | "down" => 1,
        "inline-start" | "left" => 2,
        "inline-end" | "right" => 3,
        _ => return None,
    })
}

// 背景与边框图像相关计算值类型（background-* / border-image-* / mask-mode /
// list-style-image）。R2534：抽出为 `image` 子模块以满足单文件 ≤2000 行（CLAUDE.md §5）；
// 纯数据类型机械迁移，下方 `pub use` 保持原 `property::types::*` 路径与本文件内部引用不变。
pub mod image;
pub use image::*;

/// CSS text-shadow 计算值。
#[derive(Debug, Clone, PartialEq)]
pub struct TextShadowComputedValue {
    /// 水平偏移量（px）。
    pub offset_x: f32,
    /// 垂直偏移量（px）。
    pub offset_y: f32,
    /// 模糊半径（px）。
    pub blur_radius: f32,
    /// 阴影颜色。
    pub color: zero_css_parser::values::ColorValue,
}

// rustc 1.99 移除浮点 Hash（NaN ≠ NaN / -0.0 == 0.0 违反契约）——Debug 串哈希：
// 确定性（shortest-roundtrip 跨运行稳定）含变体名与载荷文本；NaN 载荷并桶仅
// 影响 memo 命中率（非法 CSS 值），不产正确性问题。
impl std::hash::Hash for TextShadowComputedValue {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        std::hash::Hash::hash(&format!("{self:?}"), state);
    }
}

/// CSS box-shadow 计算值。
#[derive(Debug, Clone, PartialEq)]
pub struct BoxShadowComputedValue {
    /// 水平偏移量（px）。
    pub offset_x: f32,
    /// 垂直偏移量（px）。
    pub offset_y: f32,
    /// 模糊半径（px）。
    pub blur_radius: f32,
    /// 扩展半径（px）。
    pub spread_radius: f32,
    /// 阴影颜色。
    pub color: zero_css_parser::values::ColorValue,
    /// 是否为内阴影。
    pub inset: bool,
}

// rustc 1.99 移除浮点 Hash（NaN ≠ NaN / -0.0 == 0.0 违反契约）——Debug 串哈希：
// 确定性（shortest-roundtrip 跨运行稳定）含变体名与载荷文本；NaN 载荷并桶仅
// 影响 memo 命中率（非法 CSS 值），不产正确性问题。
impl std::hash::Hash for BoxShadowComputedValue {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        std::hash::Hash::hash(&format!("{self:?}"), state);
    }
}

/// CSS overflow-wrap 属性值。
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum OverflowWrapValue {
    /// normal（默认值）。
    Normal,
    /// break-word。
    BreakWord,
    /// anywhere。
    Anywhere,
}

/// CSS text-align-last 属性值。
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum TextAlignLastValue {
    /// auto（默认值）。
    Auto,
    /// start。
    Start,
    /// end。
    End,
    /// left。
    Left,
    /// right。
    Right,
    /// center。
    Center,
    /// justify。
    Justify,
    /// match-parent（css-text-3 §6.2——取父 computed text-align 语义；刀 k38374，
    /// 插值页 end→match-parent 对＋computed 页 gCS 回显闭环）。
    MatchParent,
}

/// CSS text-group-align 属性值（CSS Text 4 #text-group-align-property）。
/// 将块内行**组**（行盒整体）作为一个单元在容器行内轴上对齐——
/// 组宽 = 行组的 min-content 宽（最宽行）。
#[derive(Debug, Clone, PartialEq, Default, Hash)]
pub enum TextGroupAlignValue {
    /// none（默认——不应用组对齐）。
    #[default]
    None,
    /// start（行内起始边）。
    Start,
    /// end（行内结束边）。
    End,
    /// left。
    Left,
    /// right。
    Right,
    /// center。
    Center,
}

/// CSS font-kerning 属性值。
/// https://drafts.csswg.org/css-fonts-4/#font-kerning-prop
#[derive(Debug, Clone, Copy, PartialEq, Default, Hash)]
pub enum FontKerningValue {
    /// auto（默认值）— 由 UA 决定是否启用字距调整。
    #[default]
    Auto,
    /// normal — 启用字距调整。
    Normal,
    /// none — 禁用字距调整。
    None,
}

/// CSS font-optical-sizing 属性值（css-fonts-4 §font-optical-sizing-prop；
/// 刀 optical 2026-11-19：discrete-only，allow-discrete 可过渡面）。
/// https://drafts.csswg.org/css-fonts-4/#font-optical-sizing-prop
#[derive(Debug, Clone, Copy, PartialEq, Default, Hash)]
pub enum FontOpticalSizingValue {
    /// auto（默认值）— 按 font-size 启用光学尺寸调整。
    #[default]
    Auto,
    /// none — 禁用光学尺寸调整。
    None,
}

/// CSS font-variant-numeric 属性值。
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum FontVariantNumericValue {
    /// normal（默认值）。
    Normal,
    /// ordinal。
    Ordinal,
    /// slashed-zero。
    SlashedZero,
    /// lining-nums。
    LiningNums,
    /// oldstyle-nums。
    OldstyleNums,
    /// proportional-nums。
    ProportionalNums,
    /// tabular-nums。
    TabularNums,
    /// diagonal-fractions。
    DiagonalFractions,
    /// stacked-fractions。
    StackedFractions,
}

/// CSS font-variant-caps 属性值。
/// https://drafts.csswg.org/css-fonts-4/#font-variant-caps-prop
#[derive(Debug, Clone, Copy, PartialEq, Default, Hash)]
pub enum FontVariantCapsValue {
    /// normal（默认值）— 不激活任何 caps OpenType feature。
    #[default]
    Normal,
    /// small-caps → OT `smcp`。
    SmallCaps,
    /// all-small-caps → OT `smcp` + `c2sc`。
    AllSmallCaps,
    /// petite-caps → OT `pcap`。
    PetiteCaps,
    /// all-petite-caps → OT `pcap` + `c2pc`。
    AllPetiteCaps,
    /// unicase → OT `unic`。
    Unicase,
    /// titling-caps → OT `titl`。
    TitlingCaps,
}

/// CSS font-variant-east-asian 属性值。
/// https://drafts.csswg.org/css-fonts-4/#font-variant-east-asian-prop
#[derive(Debug, Clone, Copy, PartialEq, Default, Hash)]
pub enum FontVariantEastAsianValue {
    /// normal（默认值）。
    #[default]
    Normal,
    /// jis78 → OT `jp78`。
    Jis78,
    /// jis83 → OT `jp83`。
    Jis83,
    /// jis90 → OT `jp90`。
    Jis90,
    /// jis04 → OT `jp04`。
    Jis04,
    /// simplified → OT `smpl`。
    Simplified,
    /// traditional → OT `trad`。
    Traditional,
    /// full-width → OT `fwid`。
    FullWidth,
    /// proportional-width → OT `pwid`。
    ProportionalWidth,
    /// ruby → OT `ruby`。
    Ruby,
}

/// CSS font-variant-position 属性值。
/// https://drafts.csswg.org/css-fonts-4/#font-variant-position-prop
#[derive(Debug, Clone, Copy, PartialEq, Default, Hash)]
pub enum FontVariantPositionValue {
    /// normal（默认值）。
    #[default]
    Normal,
    /// sub → OT `subs`。
    Sub,
    /// super → OT `sups`。
    Super,
}

/// CSS direction 属性值。
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum DirectionValue {
    /// ltr（默认值）— 从左到右。
    Ltr,
    /// rtl — 从右到左。
    Rtl,
}

/// CSS unicode-bidi 属性值。
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum UnicodeBidiValue {
    /// normal（默认值）。
    Normal,
    /// embed。
    Embed,
    /// isolate。
    Isolate,
    /// bidi-override。
    BidiOverride,
    /// isolate-override。
    IsolateOverride,
    /// plaintext。
    Plaintext,
}

/// CSS tab-size 属性值。
#[derive(Debug, Clone, PartialEq)]
pub enum TabSizeValue {
    /// 数字值（空格数；k38359 放宽 f64——css-text-3 `<number>` 实数域，
    /// 插值中点小数（6.5/8.6）写面经 parse_tab_size 单源落槽，既有
    /// u32 域分数 IACVT＝CT 中点回落 inline to 值根因，FIXME 票同此）。
    Number(f64),
    /// 长度值（如 px、em）。
    Length(LengthValue),
}

// rustc 1.99 移除浮点 Hash（NaN ≠ NaN / -0.0 == 0.0 违反契约）——Debug 串哈希：
// 确定性（shortest-roundtrip 跨运行稳定）含变体名与载荷文本；NaN 载荷并桶仅
// 影响 memo 命中率（非法 CSS 值），不产正确性问题。
impl std::hash::Hash for TabSizeValue {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        std::hash::Hash::hash(&format!("{self:?}"), state);
    }
}

/// CSS overscroll-behavior 属性值。
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum OverscrollBehaviorValue {
    /// auto（默认值）— 浏览器默认滚动溢出行为。
    Auto,
    /// contain — 阻止滚动链传播。
    Contain,
    /// none — 阻止滚动链和默认溢出行为。
    None,
}

/// CSS touch-action 属性值。
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum TouchActionValue {
    /// auto（默认值）。
    Auto,
    /// none。
    None,
    /// pan-x。
    PanX,
    /// pan-y。
    PanY,
    /// pan-x pan-y。
    PanXPanY,
    /// manipulation。
    Manipulation,
}

/// CSS user-select 属性值。
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum UserSelectValue {
    /// auto（默认值）。
    Auto,
    /// text。
    Text,
    /// none。
    None,
    /// all。
    All,
    /// contain。
    Contain,
}

/// CSS will-change 属性值。
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum WillChangeValue {
    /// auto（默认值）。
    Auto,
    /// scroll-position。
    ScrollPosition,
    /// contents。
    Contents,
    /// 自定义属性名。
    Custom(String),
}

/// CSS pointer-events 属性值。
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum PointerEventsValue {
    /// auto（默认值）。
    Auto,
    /// bounding-box（css-ui-4：HTML 元素新值域）；命中测试行为同 auto。
    BoundingBox,
    /// none。
    None,
    /// visiblePainted。
    VisiblePainted,
    /// visibleFill。
    VisibleFill,
    /// visibleStroke。
    VisibleStroke,
    /// visible。
    Visible,
    /// painted。
    Painted,
    /// fill。
    Fill,
    /// stroke。
    Stroke,
    /// all。
    All,
    /// inherit。
    Inherit,
}

/// CSS flex-basis 值。
#[derive(Debug, Clone, PartialEq)]
pub enum FlexBasisValue {
    /// auto。
    Auto,
    /// content。
    Content,
    /// 长度值。
    Length(LengthValue),
    /// `stretch(<length-percentage [0,∞]>)` 函数式（css-sizing-4
    /// §funcdef-width-stretch；k38444）——主轴 stretch-fit 语义同裸关键字，
    /// 内参为 stretch 不可适用时的 fallback（FIXME(stretch-fn-layout)：
    /// converter 暂同 keyword percent(1.0) 面，indefinite 主轴 fallback
    /// 定值挂账）。
    StretchFn(LengthValue),
}

// rustc 1.99 移除浮点 Hash（NaN ≠ NaN / -0.0 == 0.0 违反契约）——Debug 串哈希：
// 确定性（shortest-roundtrip 跨运行稳定）含变体名与载荷文本；NaN 载荷并桶仅
// 影响 memo 命中率（非法 CSS 值），不产正确性问题。
impl std::hash::Hash for FlexBasisValue {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        std::hash::Hash::hash(&format!("{self:?}"), state);
    }
}

/// CSS z-index 值。
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum ZIndexValue {
    /// auto。
    Auto,
    /// 整数值。
    Integer(i32),
}

/// CSS cursor 值。
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum CursorValue {
    /// auto。
    Auto,
    /// default。
    Default,
    /// pointer。
    Pointer,
    /// move。
    Move,
    /// text。
    Text,
    /// wait。
    Wait,
    /// crosshair。
    Crosshair,
    /// help。
    Help,
    /// not-allowed。
    NotAllowed,
    /// grab。
    Grab,
    /// grabbing。
    Grabbing,
    /// col-resize。
    ColResize,
    /// row-resize。
    RowResize,
    /// ns-resize。
    NsResize,
    /// ew-resize。
    EwResize,
    /// n-resize（CSS UI 4 §cursor：单向调整关键字族；k277 恒等枚举——
    /// 此前折叠进 NsResize/EwResize 使 gCS 回显失配）。
    NResize,
    /// s-resize。
    SResize,
    /// e-resize。
    EResize,
    /// w-resize。
    WResize,
    /// ne-resize。
    NeResize,
    /// nw-resize。
    NwResize,
    /// se-resize。
    SeResize,
    /// sw-resize。
    SwResize,
    /// none。
    None,
    /// progress。
    Progress,
    /// cell。
    Cell,
    /// copy。
    Copy,
    /// alias。
    Alias,
    /// all-scroll。
    AllScroll,
    /// zoom-in。
    ZoomIn,
    /// zoom-out。
    ZoomOut,
}

/// CSS grid-auto-flow 值。
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum GridAutoFlowValue {
    /// row（默认）。
    Row,
    /// column。
    Column,
    /// dense。
    RowDense,
    /// column dense。
    ColumnDense,
}

/// CSS quotes 计算值。
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum QuotesComputedValue {
    /// none。
    None,
    /// auto。
    Auto,
    /// 引号对列表。
    Pairs(Vec<(String, String)>),
}

/// CSS content 计算值。
#[derive(Debug, Clone, PartialEq)]
pub enum ContentComputedValue {
    /// normal（默认值）。
    Normal,
    /// none。
    None,
    /// 字符串内容。
    String(String),
    /// attr() 函数引用。
    Attr(String),
    /// counter() 函数引用。
    Counter {
        /// 计数器名称。
        name: String,
        /// 可选的列表样式类型。
        style: Option<String>,
    },
    /// counters() 函数引用（嵌套计数器，CSS Lists 3）。
    /// `counters(name, sep, [style])`：取计数器在所有祖先作用域的值，按 sep 拼接。
    Counters {
        /// 计数器名称。
        name: String,
        /// 分隔字符串。
        separator: String,
        /// 可选的列表样式类型。
        style: Option<String>,
    },
    /// `url(...)` 图片引用（generated content image，R1988）。
    Url(String),
    /// 渐变函数（R4045，CSS Content 3：content 接受 \<image\>）。元素 content:\<gradient\>
    /// → element-becomes-replaced-with-gradient，paint 按内容盒绘制渐变。
    Gradient(values::GradientValue),
    /// image-set() 响应式图像（g46，css-content-3 #content-property：content-list
    /// 接受 `<image>`）。复用 css-parser [`values::ImageSetValue`] 直通（分辨率/
    /// 选项文法同一模型）；渲染面 FIXME: 替换图像绘制挂账（computed 串化已通）。
    ImageSet(values::ImageSetValue),
    /// 多 item 混合内容序列（`"Chapter " counter(c) ": "`）。复用 css-parser
    /// 的 ContentListItem（Str/Counter）；paint 期逐 item 解析拼文本。
    List(Vec<values::ContentListItem>),
    /// filter(<image>, <filter-value-list>?) 图像函数（filter-effects-1 #FilterCSSImageValue，
    /// R5022）——content 接受 \<image\>，滤镜经图像函数施加于内层图像。
    Filtered {
        /// 被滤镜的内层图像（url / gradient / 嵌套 filter）。
        image: Box<ContentComputedValue>,
        /// 滤镜函数计算值列表（可为空 = 无滤镜）。
        filters: Vec<FilterComputedValue>,
    },
    /// image(rgba(0, 0, 0, 0)) — light-dark() 支内 none 的 computed 展开
    ///（css-color-5 #valdef-light-dark-none：light-dark() 图像上下文内的 none
    /// 计算为透明图像，序列化 `image(rgba(0, 0, 0, 0))`；与顶层 none
    ///（序列化 `none`）分野。同 BackgroundImageComputedValue::TransparentImage 形）。
    TransparentImage,
}

// rustc 1.99 移除浮点 Hash（NaN ≠ NaN / -0.0 == 0.0 违反契约）——Debug 串哈希：
// 确定性（shortest-roundtrip 跨运行稳定）含变体名与载荷文本；NaN 载荷并桶仅
// 影响 memo 命中率（非法 CSS 值），不产正确性问题。
impl std::hash::Hash for ContentComputedValue {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        std::hash::Hash::hash(&format!("{self:?}"), state);
    }
}

impl ContentComputedValue {
    /// filter() 包裹时返回内层图像，否则返回自身（消费方递归剥壳用，R5022）。
    pub fn inner(&self) -> &ContentComputedValue {
        match self {
            ContentComputedValue::Filtered { image, .. } => image,
            other => other,
        }
    }
}

/// CSS grid line 值（用于 grid-column-start/end、grid-row-start/end）。
///
/// `<grid-line>` 文法（https://drafts.csswg.org/css-grid-2/#typedef-grid-line）：
/// `auto | <custom-ident> | [<integer> && <custom-ident>?] | [ span && <integer>? && <custom-ident>? ]`
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum GridLineValue {
    /// auto。
    Auto,
    /// 行号（1-based，负数为从末尾计数）+ 可选命名线（`1`、`-2`、`1 a`、`a 3`）。
    Line {
        /// 行号，非 0。
        line: i16,
        /// `<custom-ident>` 命名线。
        name: Option<String>,
    },
    /// `span` 组合（`span`、`span 2`、`span a`、`span 2 a`）。
    Span {
        /// 正整数轨道数（≠0）。
        count: Option<u16>,
        /// `<custom-ident>` 命名线。
        name: Option<String>,
    },
    /// 命名区域或命名网格线（grid-area: header / grid-column-start: content-start）。
    Name(String),
}

/// CSS scroll-snap-type 计算值。
///
/// 包含吸附严格度和轴方向。
#[derive(Debug, Clone, PartialEq)]
pub struct ScrollSnapType {
    /// 吸附严格度。
    pub strictness: ScrollSnapStrictness,
    /// 吸附轴。
    pub axis: ScrollSnapAxis,
}

// rustc 1.99 移除浮点 Hash（NaN ≠ NaN / -0.0 == 0.0 违反契约）——Debug 串哈希：
// 确定性（shortest-roundtrip 跨运行稳定）含变体名与载荷文本；NaN 载荷并桶仅
// 影响 memo 命中率（非法 CSS 值），不产正确性问题。
impl std::hash::Hash for ScrollSnapType {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        std::hash::Hash::hash(&format!("{self:?}"), state);
    }
}

/// scroll-snap-type 严格度。
#[derive(Debug, Clone, PartialEq)]
pub enum ScrollSnapStrictness {
    /// none — 不吸附。
    None,
    /// mandatory — 必须吸附。
    Mandatory,
    /// proximity — 接近时吸附。
    Proximity,
}

/// CSS scroll-snap-align 计算值。
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum ScrollSnapAlign {
    /// none。
    None,
    /// start。
    Start,
    /// end。
    End,
    /// center。
    Center,
}

/// CSS scroll-snap-stop 计算值。
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum ScrollSnapStop {
    /// normal。
    Normal,
    /// always。
    Always,
}

/// CSS scroll-padding 计算值。
#[derive(Debug, Clone, PartialEq)]
pub enum ScrollPadding {
    /// auto。
    Auto,
    /// 长度值（px）。
    Length(f32),
}

// rustc 1.99 移除浮点 Hash（NaN ≠ NaN / -0.0 == 0.0 违反契约）——Debug 串哈希：
// 确定性（shortest-roundtrip 跨运行稳定）含变体名与载荷文本；NaN 载荷并桶仅
// 影响 memo 命中率（非法 CSS 值），不产正确性问题。
impl std::hash::Hash for ScrollPadding {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        std::hash::Hash::hash(&format!("{self:?}"), state);
    }
}

/// CSS container-type 计算值。
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum ContainerType {
    /// normal。
    Normal,
    /// size。
    Size,
    /// inline-size。
    InlineSize,
}

/// 属性值枚举，用于 PropertyRegistry 返回的初始值。
#[derive(Debug, Clone, PartialEq)]
pub enum PropertyValue {
    /// Computed CSS text for properties stored in the shared keyword table.
    CssText(&'static str),
    /// 长度值。
    Length(LengthValue),
    /// 颜色值。
    Color(ColorValue),
    /// display 值。
    Display(DisplayValue),
    /// position 值。
    Position(PositionValue),
    /// float 值。
    Float(zero_css_parser::values::FloatValue),
    /// clear 值。
    Clear(zero_css_parser::values::ClearValue),
    /// list-style-type 值。
    ListStyleType(zero_css_parser::values::ListStyleTypeValue),
    /// list-style-position 值。
    ListStylePosition(zero_css_parser::values::ListStylePositionValue),
    /// list-style-image 值。
    ListStyleImage(ListStyleImageComputedValue),
    /// overflow 值。
    Overflow(OverflowValue),
    /// overflow-clip-margin 值（CSS Overflow 3 §3）。
    OverflowClipMargin(OverflowClipMarginValue),
    /// flex-direction 值。
    FlexDirection(FlexDirectionValue),
    /// flex-wrap 值。
    FlexWrap(FlexWrapValue),
    /// 对齐值。
    Alignment(AlignmentValue),
    /// box-sizing 值。
    BoxSizing(BoxSizingValue),
    /// visibility 值。
    Visibility(VisibilityValue),
    /// content-visibility 值。
    ContentVisibility(ContentVisibilityValue),
    /// font-weight 值。
    FontWeight(FontWeightValue),
    /// font-style 值。
    FontStyle(FontStyleValue),
    /// border-style 值。
    BorderStyle(BorderStyleValue),
    /// outline-style 值。
    OutlineStyle(OutlineStyleValue),
    /// line-height 值。
    LineHeight(LineHeightValue),
    /// font-size-adjust 值。
    FontSizeAdjust(FontSizeAdjustValue),
    /// text-align 值。
    TextAlign(TextAlignValue),
    /// text-decoration 值。
    TextDecoration(TextDecorationValue),
    /// text-decoration-line 值。
    TextDecorationLine(TextDecorationLineValue),
    /// text-decoration-color 值。
    TextDecorationColor(ColorValue),
    /// text-decoration-style 值。
    TextDecorationStyle(TextDecorationStyleValue),
    /// text-decoration-thickness 值（CSS Text Decoration 4 §2.3）。R1402。
    TextDecorationThickness(TextDecorationThicknessValue),
    /// text-decoration-inset 值（CSS Text Decoration 4 §2.4）。R1607。
    TextDecorationInset(zero_css_parser::values::TextDecorationInsetValue),
    /// text-underline-offset 值（CSS Text Decoration 4 §2.5，继承）。
    TextUnderlineOffset(zero_css_parser::values::TextUnderlineOffsetValue),
    /// text-decoration-skip-spaces 值（CSS Text Decoration 4，不继承）。R5204。
    TextDecorationSkipSpaces(zero_css_parser::values::TextDecorationSkipSpacesValue),
    /// text-emphasis-style 值（CSS Text Decoration 3 §3.1）。
    TextEmphasisStyle(TextEmphasisStyleValue),
    /// text-emphasis-position 值（§3.2）。
    TextEmphasisPosition(TextEmphasisPositionValue),
    /// ruby-position 值（CSS Ruby 1 §ruby-position）。
    RubyPosition(RubyPositionValue),
    /// text-emphasis-color 值（CSS Text Decoration 3 §3.3，继承）。R2523。
    TextEmphasisColor(ColorValue),
    /// text-transform 值。
    TextTransform(TextTransformValue),
    /// white-space 值。
    WhiteSpace(WhiteSpaceValue),
    /// white-space-collapse 值（css-text-4 §white-space-collapse）。刀 k38365。
    WhiteSpaceCollapse(WhiteSpaceCollapseValue),
    /// text-wrap-mode 值（css-text-4 §text-wrap-mode）。刀 k38365。
    TextWrapMode(TextWrapModeValue),
    /// text-wrap-style 值（css-text-4 §text-wrap-style）。刀 k38371。
    TextWrapStyle(TextWrapStyleValue),
    /// white-space-trim 值（css-text-4 §white-space-trim）。刀 k38365。
    WhiteSpaceTrim(WhiteSpaceTrimValue),
    /// text-overflow 值。
    TextOverflow(TextOverflowValue),
    /// transform-box 值（CSS Transforms 1 §transform-box，非继承）。
    TransformBox(TransformBoxValue),
    /// stroke-width 值（SVG2 §11.4 presentation，非继承；number = 用户单位存 Px）。
    StrokeWidth(LengthValue),
    /// flex-basis 值。
    FlexBasis(FlexBasisValue),
    /// z-index 值。
    ZIndex(ZIndexValue),
    /// cursor 值。
    Cursor(CursorValue),
    /// 数值（opacity, flex-grow, flex-shrink）。
    Number(f64),
    /// 整数（order）。
    Integer(i32),
    /// 字符串列表（font-family）。
    StringList(Vec<String>),
    /// 时间函数列表（transition-timing-function、animation-timing-function）。
    TimingFunctionList(Vec<zero_css_parser::values::TimingFunctionValue>),
    /// 动画方向列表（animation-direction）。
    AnimationDirectionList(Vec<zero_css_parser::values::AnimationDirectionValue>),
    /// 动画填充模式列表（animation-fill-mode）。
    AnimationFillModeList(Vec<zero_css_parser::values::AnimationFillModeValue>),
    /// 动画播放状态列表（animation-play-state）。
    AnimationPlayStateList(Vec<zero_css_parser::values::AnimationPlayStateValue>),
    /// 动画合成操作列表（animation-composition，css-animations-2）。
    AnimationCompositionList(Vec<zero_css_parser::values::AnimationCompositionValue>),
    /// 可选浮点数列表（animation-iteration-count，None 表示 infinite）。
    OptionalNumberList(Vec<Option<f64>>),
    /// grid-auto-flow 值。
    GridAutoFlow(GridAutoFlowValue),
    /// grid line 值（grid-column-start/end、grid-row-start/end）。
    GridLine(GridLineValue),
    /// transform 值。
    Transform(zero_css_parser::values::TransformValue),
    /// transform-style 值。
    TransformStyle(TransformStyleValue),
    /// backface-visibility 值。
    BackfaceVisibility(BackfaceVisibilityValue),
    /// 可选字符串（grid-template-columns/rows、grid-auto-rows/columns）。
    OptionalString(Option<String>),
    /// scroll-snap-type 值。
    ScrollSnapType(ScrollSnapType),
    /// scroll-snap-align 值。
    ScrollSnapAlign(ScrollSnapAlign),
    /// scroll-snap-stop 值。
    ScrollSnapStop(ScrollSnapStop),
    /// scroll-padding 值。
    ScrollPadding(ScrollPadding),
    /// container-type 值。
    ContainerType(ContainerType),
    /// container-name 值。
    ContainerName(Option<String>),
    /// vertical-align 值。
    VerticalAlign(VerticalAlignValue),
    /// word-break 值。
    WordBreak(WordBreakValue),
    /// text-justify 值。
    TextJustify(TextJustifyValue),
    /// hyphenate-limit-chars 值。
    HyphenateLimitChars(HyphenateLimitCharsValue),
    /// hyphenate-character 值。
    HyphenateCharacter(HyphenateCharacterValue),
    /// line-break 值（CSS Text 3 §5.3）。
    LineBreak(LineBreakValue),
    /// text-autospace 值。
    TextAutospace(TextAutospaceValue),
    /// text-autospace-size 值（css-text-4 §8 `<number>`，k38368）。
    TextAutospaceSize(TextAutospaceSizeValue),
    /// text-spacing-trim 值（css-text-4 §9.3，k38370）。
    TextSpacingTrim(TextSpacingTrimValue),
    /// text-spacing 简写值（css-text-4 §9.4，k38370；registry 初值臂）。
    TextSpacing(TextSpacingShorthandValue),
    /// wrap-inside 值（css-text-4 ED，k38373）。
    WrapInside(WrapInsideValue),
    /// hanging-punctuation 值（CSS Text 3 §5，k38373）。
    HangingPunctuation(HangingPunctuationValue),
    /// text-fit 值（css-text-5 ED，k38373）。
    TextFit(TextFitValue),
    /// writing-mode 值。
    WritingMode(WritingModeValue),
    /// text-indent 值。
    TextIndent(TextIndentValue),
    /// table-layout 值。
    TableLayout(TableLayoutValue),
    /// caption-side 值。
    CaptionSide(CaptionSideValue),
    /// border-collapse 值。
    BorderCollapse(BorderCollapseValue),
    /// resize 值。
    Resize(ResizeValue),
    /// counter-reset 值。
    CounterReset(Vec<CounterActionValue>),
    /// counter-increment 值。
    CounterIncrement(Vec<CounterActionValue>),
    /// counter-set 值。
    CounterSet(Vec<CounterActionValue>),
    /// content 值。
    Content(ContentComputedValue),
    /// quotes 值。
    Quotes(QuotesComputedValue),
    /// page-break 值。
    PageBreak(PageBreakValue),
    /// box-decoration-break 值。
    BoxDecorationBreak(BoxDecorationBreakValue),
    /// image-rendering 值。
    ImageRendering(ImageRenderingValue),
    /// isolation 值。
    Isolation(IsolationValue),
    /// overlay 值（CSS Position 4）。
    Overlay(OverlayValue),
    /// break-inside 值。
    BreakInside(BreakInsideValue),
    /// break-before 值。
    BreakBefore(BreakValue),
    /// break-after 值。
    BreakAfter(BreakValue),
    /// column-rule-width 值（css-gaps-1 `<line-width-list>`；纯值 = 单段列表）。
    ColumnRuleWidth(Vec<zero_css_parser::values::RuleWidthSegment>),
    /// row-rule-width 值（css-gaps-1 §column-row-rule-width，与 column 同文法）。
    RowRuleWidth(Vec<zero_css_parser::values::RuleWidthSegment>),
    /// column-rule-style 值（css-gaps-1 `<line-style-list>`；纯关键字 = 单段列表）。
    ColumnRuleStyle(Vec<zero_css_parser::values::RuleStyleSegment>),
    /// row-rule-style 值（css-gaps-1 §column-row-rule-style，与 column 同文法）。
    RowRuleStyle(Vec<zero_css_parser::values::RuleStyleSegment>),
    /// overscroll-behavior 值。
    OverscrollBehavior(OverscrollBehaviorValue),
    /// touch-action 值。
    TouchAction(TouchActionValue),
    /// user-select 值。
    UserSelect(UserSelectValue),
    /// will-change 值（多 ident 列表）。
    WillChange(Vec<WillChangeValue>),
    /// pointer-events 值。
    PointerEvents(PointerEventsValue),
    /// overflow-wrap 值。
    OverflowWrap(OverflowWrapValue),
    /// text-align-all 值（刀 k38373，css-text-4；复用 TextAlignValue 存形——
    /// spec 值域无 justify-all，validate overaccept FIXME 挂账）。
    TextAlignAll(TextAlignValue),
    /// text-align-last 值。
    TextAlignLast(TextAlignLastValue),
    /// text-group-align 值（CSS Text 4）。
    TextGroupAlign(TextGroupAlignValue),
    /// font-kerning 值。
    FontKerning(FontKerningValue),
    /// font-optical-sizing 值。
    FontOpticalSizing(FontOpticalSizingValue),
    /// font-variant-numeric 值。
    FontVariantNumeric(FontVariantNumericValue),
    /// font-variant-caps 值。
    FontVariantCaps(FontVariantCapsValue),
    /// font-variant-east-asian 值。
    FontVariantEastAsian(FontVariantEastAsianValue),
    /// font-variant-position 值。
    FontVariantPosition(FontVariantPositionValue),
    /// font-variant-alternates 值。
    FontVariantAlternates(FontVariantAlternatesValue),
    /// font-feature-settings 值。
    FontFeatureSettings(FontFeatureSettingsValue),
    /// font-variation-settings 值。
    FontVariationSettings(FontVariationSettingsValue),
    /// font-variant-ligatures 值。
    FontVariantLigatures(FontVariantLigaturesValue),
    /// font-synthesis 值。
    FontSynthesis(FontSynthesisValue),
    /// direction 值。
    Direction(DirectionValue),
    /// unicode-bidi 值。
    UnicodeBidi(UnicodeBidiValue),
    /// tab-size 值。
    TabSize(TabSizeValue),
    /// column-count 值。
    ColumnCount(ColumnCountComputedValue),
    /// column-width 值。
    ColumnWidth(ColumnWidthComputedValue),
    /// column-fill 值。
    ColumnFill(ColumnFillComputedValue),
    /// column-height 值（css-multicol-2）。
    ColumnHeight(ColumnHeightComputedValue),
    /// column-wrap 值（css-multicol-2）。
    ColumnWrap(ColumnWrapComputedValue),
    /// column-span 值。
    ColumnSpan(ColumnSpanComputedValue),
    /// object-fit 值。
    ObjectFit(ObjectFitComputedValue),
    /// filter 值（多函数列表）。
    Filter(Vec<FilterComputedValue>),
    /// contain 值。
    Contain(ContainComputedValue),
    /// column-rule-color 值（css-gaps-1 `<line-color-list>`；纯色 = 单段列表）。
    ColumnRuleColor(Vec<zero_css_parser::values::RuleColorSegment>),
    /// row-rule-color 值（css-gaps-1 §column-row-rule-color，与 column 同文法）。
    RowRuleColor(Vec<zero_css_parser::values::RuleColorSegment>),
    // css-gaps-1 §inset：8 longhand 槽值（`overlap-join | <length-percentage>`，
    // 初值 0px 非继承）。
    /// column-rule-inset-cap-start 值。
    ColumnRuleInsetCapStart(zero_css_parser::values::RuleInsetComponent),
    /// column-rule-inset-cap-end 值。
    ColumnRuleInsetCapEnd(zero_css_parser::values::RuleInsetComponent),
    /// column-rule-inset-junction-start 值。
    ColumnRuleInsetJunctionStart(zero_css_parser::values::RuleInsetComponent),
    /// column-rule-inset-junction-end 值。
    ColumnRuleInsetJunctionEnd(zero_css_parser::values::RuleInsetComponent),
    /// row-rule-inset-cap-start 值。
    RowRuleInsetCapStart(zero_css_parser::values::RuleInsetComponent),
    /// row-rule-inset-cap-end 值。
    RowRuleInsetCapEnd(zero_css_parser::values::RuleInsetComponent),
    /// row-rule-inset-junction-start 值。
    RowRuleInsetJunctionStart(zero_css_parser::values::RuleInsetComponent),
    /// row-rule-inset-junction-end 值。
    RowRuleInsetJunctionEnd(zero_css_parser::values::RuleInsetComponent),
    /// column-rule-break 值（css-gaps-1 §break）。
    ColumnRuleBreak(zero_css_parser::values::RuleBreakValue),
    /// row-rule-break 值。
    RowRuleBreak(zero_css_parser::values::RuleBreakValue),
    /// column-rule-visibility-items 值（css-gaps-1 §visibility-items）。
    ColumnRuleVisibilityItems(zero_css_parser::values::RuleVisibilityItemsValue),
    /// row-rule-visibility-items 值。
    RowRuleVisibilityItems(zero_css_parser::values::RuleVisibilityItemsValue),
    /// rule-overlap 值（css-gaps-1 §overlap）。
    RuleOverlap(zero_css_parser::values::RuleOverlapValue),
    /// appearance 值。
    Appearance(AppearanceComputedValue),
    /// accent-color 值。
    AccentColor(AccentColorComputedValue),
    /// caret-color 值。
    CaretColor(CaretColorComputedValue),
    /// caret-shape 值。
    CaretShape(CaretShapeComputedValue),
    /// mix-blend-mode 值。
    MixBlendMode(MixBlendModeComputedValue),
    /// scrollbar-width 值。
    ScrollbarWidth(ScrollbarWidthComputedValue),
    /// scrollbar-gutter 值。
    ScrollbarGutter(ScrollbarGutterComputedValue),
    /// text-wrap 值。
    TextWrap(TextWrapComputedValue),
    /// hyphens 值。
    Hyphens(HyphensComputedValue),
    /// line-clamp 值。
    LineClamp(LineClampComputedValue),
    /// text-box-trim 值（CSS Inline Layout 3 §4.1）。
    TextBoxTrim(super::TextBoxTrimValue),
    /// text-box-edge 值（CSS Inline Layout 3 §4.2）。
    TextBoxEdge(super::TextBoxEdgeValue),
    /// background-image 值。
    BackgroundImage(BackgroundImageComputedValue),
    /// background-position 值（多层 `<position>#`）。
    BackgroundPosition(Vec<BackgroundPositionComputedValue>),
    /// object-position 值（单个 `<position>`，非多层——R2311 从 BackgroundPosition 分离）。
    ObjectPosition(BackgroundPositionComputedValue),
    /// background-repeat 值。
    BackgroundRepeat(Vec<BackgroundRepeatComputedValue>),
    /// background-size 值。
    BackgroundSize(Vec<BackgroundSizeComputedValue>),
    /// background-attachment 值。
    BackgroundAttachment(BackgroundAttachmentComputedValue),
    /// background-clip 值。
    BackgroundClip(BackgroundClipComputedValue),
    /// background-blend-mode 值（逐层混合模式列表，css-compositing-1；关键字集合同
    /// mix-blend-mode，复用其值类型）。
    BackgroundBlendMode(Vec<MixBlendModeComputedValue>),
    /// background-origin 值。
    BackgroundOrigin(BackgroundOriginComputedValue),
    /// border-image-source 值。
    BorderImageSource(BorderImageSourceComputedValue),
    /// border-image-slice 值。
    BorderImageSlice(BorderImageSliceComputedValue),
    /// border-image-width 值。
    BorderImageWidth(BorderImageWidthComputedValue),
    /// border-image-repeat 值。
    BorderImageRepeat(BorderImageRepeatComputedValue),
    /// border-image-outset 值。
    BorderImageOutset(BorderImageOutsetComputedValue),
    /// text-shadow 值（多阴影列表）。
    TextShadow(Vec<TextShadowComputedValue>),
    /// box-shadow 值。
    BoxShadow(Vec<BoxShadowComputedValue>),
    /// clip-path 值。
    ClipPath(ClipPathComputedValue),
    /// shape-outside 值（css-shapes-1 §3：`none | <basic-shape>`，与 clip-path
    /// 同 basic-shape 族共享文法）。
    ShapeOutside(ShapeOutsideComputedValue),
    /// shape-margin 值（css-shapes-1 §shape-margin-property：非负
    /// `<length-percentage>`，em/物理单位 apply 期折 px、% 保留）。
    ShapeMargin(LengthValue),
    /// border-shape 值（css-borders-4 §7，R4534）。
    BorderShape(BorderShapeComputedValue),
    /// clip 属性值（已弃用的 CSS2 裁剪属性）。
    Clip(ClipRectComputedValue),
    /// mask-image 值。
    MaskImage(Vec<BackgroundImageComputedValue>),
    /// mask-mode 值。
    MaskMode(MaskModeComputedValue),
    /// mask-position 值（css-masking-1 §5.3，复用 background-position 形）。
    MaskPosition(Vec<BackgroundPositionComputedValue>),
    /// mask-size 值（css-masking-1 §5.3，复用 background-size 形）。
    MaskSize(Vec<BackgroundSizeComputedValue>),
    /// mask-repeat 值（css-masking-1 §5.3，复用 background-repeat 形）。
    MaskRepeat(Vec<BackgroundRepeatComputedValue>),
    /// mask-clip 值（css-masking-1 §5.4）。
    MaskClip(Vec<MaskClipComputedValue>),
    /// clip-rule 值（css-masking-1 §the-clip-rule——CLR 刀注册面初值补全）。
    ClipRule(ClipRuleComputedValue),
    /// stroke-dasharray 值（fill-stroke 描边文法——RANDOM3a 注册面初值补全）。
    StrokeDashArray(StrokeDashArrayComputedValue),
    /// mask-origin 值（css-masking-1 §5.5）。
    MaskOrigin(Vec<MaskGeometryBoxComputedValue>),
    /// mask-composite 值（css-masking-1 §5.6）。
    MaskComposite(Vec<MaskCompositeComputedValue>),
    /// justify-items 值。
    JustifyItems(JustifyItemsValue),
    /// justify-self 值。
    JustifySelf(JustifySelfValue),
    /// align-content 值。
    AlignContent(AlignContentValue),
    /// empty-cells 值。
    EmptyCells(EmptyCellsComputedValue),
    /// border-spacing 值。
    BorderSpacing(BorderSpacingComputedValue),
    /// contain-intrinsic-size 值（width, height 分量；None = 不覆盖）。CSS Sizing 4。
    ContainIntrinsicSize(Option<LengthValue>, Option<LengthValue>),
    /// color-scheme 值（true = dark scheme）。CSS Color Adjust。
    ColorScheme(bool),
}

// ── 3D Transform 相关枚举 ──────────────────────────────────────────────

/// transform-style 属性值。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TransformStyleValue {
    /// flat。
    Flat,
    /// preserve-3d。
    Preserve3d,
}

/// backface-visibility 属性值。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BackfaceVisibilityValue {
    /// visible。
    Visible,
    /// hidden。
    Hidden,
}

/// CSS column-count 属性值。
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum ColumnCountComputedValue {
    /// auto。
    Auto,
    /// 正整数值。
    Number(u32),
}

/// CSS column-width 属性值。
#[derive(Debug, Clone, PartialEq)]
pub enum ColumnWidthComputedValue {
    /// auto。
    Auto,
    /// 长度值。
    Length(LengthValue),
}

// rustc 1.99 移除浮点 Hash（NaN ≠ NaN / -0.0 == 0.0 违反契约）——Debug 串哈希：
// 确定性（shortest-roundtrip 跨运行稳定）含变体名与载荷文本；NaN 载荷并桶仅
// 影响 memo 命中率（非法 CSS 值），不产正确性问题。
impl std::hash::Hash for ColumnWidthComputedValue {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        std::hash::Hash::hash(&format!("{self:?}"), state);
    }
}

/// CSS column-fill 属性值。
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum ColumnFillComputedValue {
    /// balance — 均衡分配内容到各列（默认值）。
    Balance,
    /// auto — 按顺序填充列。
    Auto,
}

/// CSS column-height 属性值（css-multicol-2 <https://drafts.csswg.org/css-multicol-2/#ch>）。
///
/// 固定每个 column box 的块向高度（区别于容器 height / 平衡列高）。
/// `auto`（默认）= 不固定，列高由平衡/容器高决定（css-multicol-1 行为）。
#[derive(Debug, Clone, PartialEq)]
pub enum ColumnHeightComputedValue {
    /// auto — 不固定列高（默认）。
    Auto,
    /// 长度值 — 每列块向高度。
    Length(LengthValue),
}

// rustc 1.99 移除浮点 Hash（NaN ≠ NaN / -0.0 == 0.0 违反契约）——Debug 串哈希：
// 确定性（shortest-roundtrip 跨运行稳定）含变体名与载荷文本；NaN 载荷并桶仅
// 影响 memo 命中率（非法 CSS 值），不产正确性问题。
impl std::hash::Hash for ColumnHeightComputedValue {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        std::hash::Hash::hash(&format!("{self:?}"), state);
    }
}

/// CSS column-wrap 属性值（css-multicol-2 <https://drafts.csswg.org/css-multicol-2/#cwr>）。
///
/// 列溢出容器行宽时是否换行到下方新列行（column row）。`auto`（默认）
/// 由 UA 决定——chromium 在 column-height 固定列高时按 wrap 处理
/// （column-height-010 实证「column-wrap:auto - should wrap」）。
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum ColumnWrapComputedValue {
    /// auto — UA 决定（布局层按 wrap 处理）。
    Auto,
    /// wrap — 溢出列换行到下方新列行。
    Wrap,
    /// nowrap — 溢出列沿 inline 方向延伸（css-multicol-1 行为）。
    Nowrap,
}

/// CSS column-span 属性值。
///
/// §6.1：`column-span: all` 使元素脱离列流，跨越 multicol 容器全宽
/// （成为「spanner」），将其上下内容分成独立平衡的列区域。默认 `none`
/// （留在列流中）。ZW 仅支持 `all`/`none`（`column-span` 在 css-multicol-1
/// 只有这两值）。
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum ColumnSpanComputedValue {
    /// none — 元素留在正常列流中（默认）。
    None,
    /// all — 元素跨越所有列（spanner）。
    All,
}

/// CSS object-fit 属性值。
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum ObjectFitComputedValue {
    /// fill。
    Fill,
    /// contain。
    Contain,
    /// cover。
    Cover,
    /// none。
    None,
    /// scale-down。
    ScaleDown,
}

/// CSS filter 属性值。
#[derive(Debug, Clone, PartialEq)]
pub enum FilterComputedValue {
    /// none。
    None,
    /// blur(px)。
    Blur(f32),
    /// brightness(number)。
    Brightness(f32),
    /// contrast(number)。
    Contrast(f32),
    /// grayscale(number)。
    Grayscale(f32),
    /// hue-rotate(deg)。
    HueRotate(f32),
    /// invert(number)。
    Invert(f32),
    /// opacity(number)。
    Opacity(f32),
    /// saturate(number)。
    Saturate(f32),
    /// sepia(number)。
    Sepia(f32),
    /// drop-shadow(x-offset, y-offset, blur-radius, color)。
    DropShadow(f32, f32, f32, ColorValue),
    /// url(#id)——SVG `<filter>` 引用（R4273，filter-effects-1 #typedef-filter-url）。
    Url(String),
}

// rustc 1.99 移除浮点 Hash（NaN ≠ NaN / -0.0 == 0.0 违反契约）——Debug 串哈希：
// 确定性（shortest-roundtrip 跨运行稳定）含变体名与载荷文本；NaN 载荷并桶仅
// 影响 memo 命中率（非法 CSS 值），不产正确性问题。
impl std::hash::Hash for FilterComputedValue {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        std::hash::Hash::hash(&format!("{self:?}"), state);
    }
}

/// CSS clip-path 属性计算值。
///
/// 直接复用 css-parser 的 ClipPathValue 类型，
/// 因为计算阶段不需要额外转换。
pub type ClipPathComputedValue = zero_css_parser::values::ClipPathValue;

/// shape-outside 计算值（css-shapes-1 §shape-outside：
/// `none | [ <basic-shape> || <shape-box> ]`）。
///
/// 独立 wrapper 而非 [`ClipPathComputedValue`] 别名：文法比 clip-path 多出
/// 裸 `<shape-box>` 形态（margin-box 等），共享枚举不加变体以免波及
/// clip-path paint/interp 面；`<basic-shape>` 分支复用 parse_clip_path
/// 裁决单点。FIXME: `<basic-shape> <shape-box>` 后缀组合形未建模（corpus 现值均为裸形态）。
#[derive(Debug, Clone, PartialEq)]
pub enum ShapeOutsideComputedValue {
    /// none — 浮动元素无避让形状（默认值）。
    None,
    /// `<basic-shape>`（inset/circle/ellipse/polygon/shape/path/rect/xywh）。
    Shape(zero_css_parser::values::ClipPathValue),
    /// 裸 `<shape-box>` 关键字——避让形状即引用盒本身。
    Box(ShapeOutsideBoxKind),
}

// rustc 1.99 移除浮点 Hash（NaN ≠ NaN / -0.0 == 0.0 违反契约）——Debug 串哈希：
// 确定性（shortest-roundtrip 跨运行稳定）含变体名与载荷文本；NaN 载荷并桶仅
// 影响 memo 命中率（非法 CSS 值），不产正确性问题。
impl std::hash::Hash for ShapeOutsideComputedValue {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        std::hash::Hash::hash(&format!("{self:?}"), state);
    }
}

/// shape-outside `<shape-box>` 关键字（css-shapes-1 §shape-box-value；
/// 不含 clip-path geometry-box 的 bound-border-box 等扩展）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShapeOutsideBoxKind {
    /// content-box。
    ContentBox,
    /// padding-box。
    PaddingBox,
    /// border-box。
    BorderBox,
    /// margin-box。
    MarginBox,
}

impl ShapeOutsideBoxKind {
    /// CSS 关键字原文（计算值串化即此形）。
    pub fn as_css_str(self) -> &'static str {
        match self {
            ShapeOutsideBoxKind::ContentBox => "content-box",
            ShapeOutsideBoxKind::PaddingBox => "padding-box",
            ShapeOutsideBoxKind::BorderBox => "border-box",
            ShapeOutsideBoxKind::MarginBox => "margin-box",
        }
    }
}

/// clip-rule 计算值（css-masking-1 §the-clip-rule：`nonzero | evenodd`，
/// 初值 nonzero、inherited）。计算值通道仅承载枚举（对 SVG 裁剪的渲染联动
/// 未建模——FIXME: HTML 内容侧 fill-rule 语义挂账）。
// https://drafts.fxtf.org/css-masking-1/#the-clip-rule
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ClipRuleComputedValue {
    /// nonzero（默认值）。
    Nonzero,
    /// evenodd。
    Evenodd,
}

impl ClipRuleComputedValue {
    /// CSS 关键字原文（计算值串化即此形）。
    pub fn as_css_str(self) -> &'static str {
        match self {
            ClipRuleComputedValue::Nonzero => "nonzero",
            ClipRuleComputedValue::Evenodd => "evenodd",
        }
    }
}

/// stroke-dasharray 计算值（css-fill-strokes `stroke-dasharray`：初始 none、
/// 值形 `<length-percentage>#`、非继承）。渲染联动未建模——FIXME: 描边虚线
/// 渲染挂账（RANDOM3 后续刀接线 apply 臂）。
// https://drafts.csswg.org/css-fill-strokes/#stroke-dasharray-property
#[derive(Debug, Clone, PartialEq)]
pub enum StrokeDashArrayComputedValue {
    /// none（初始——实线描边）。
    None,
    /// `<length-percentage>#` 原文保留形（值臂未接线）。
    Raw(String),
}

/// R4248（CSS Borders 4 §corner-shaping）：corner-shape 计算值。
pub type CornerShapeComputedValue = zero_css_parser::values::CornerShapeValue;
/// border-shape 计算值（css-borders-4 §7，R4534）。
pub type BorderShapeComputedValue = zero_css_parser::values::BorderShapeValue;

/// CSS clip 属性计算值。
///
/// 直接复用 css-parser 的 ClipRectValue 类型。
pub type ClipRectComputedValue = zero_css_parser::values::ClipRectValue;

// ── ComputedStyle ─────────────────────────────────────────────────────

/// CSS justify-items 值。
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum JustifyItemsValue {
    /// auto。
    Auto,
    /// normal（默认值）。
    Normal,
    /// start。
    Start,
    /// end。
    End,
    /// center。
    Center,
    /// stretch。
    Stretch,
    /// baseline。
    Baseline,
    /// left（CSS Box Align 3 物理位置关键字，LTR 水平映射 start）。R2382。
    Left,
    /// right（CSS Box Align 3 物理位置关键字，LTR 水平映射 end）。R2382。
    Right,
    // ── 刀 k366（css-align parsing 语料钉面：justify-items 计算值全词汇）──
    /// self-start（item-relative 起点，计算值保形）。布局 ≡ [`JustifyItemsValue::Start`]。
    SelfStart,
    /// self-end（item-relative 终点，计算值保形）。布局 ≡ [`JustifyItemsValue::End`]。
    SelfEnd,
    /// flex-start（计算值串化 `flow-start`——本语料代 flow-relative 规范化；
    /// 布局 ≡ [`JustifyItemsValue::Start`]）。
    FlexStart,
    /// flex-end（计算值串化 `flow-end`；布局 ≡ [`JustifyItemsValue::End`]）。
    FlexEnd,
    /// last baseline（计算值保形；布局按 [`JustifyItemsValue::Baseline`] 等价回退）。
    LastBaseline,
    /// legacy（css-align-3 §5.3 legacy 值；计算值折算 `normal`）。
    Legacy,
    /// legacy left（计算值保形）。
    LegacyLeft,
    /// legacy center（计算值保形）。
    LegacyCenter,
    /// legacy right（计算值保形）。
    LegacyRight,
    /// safe start。布局 ≡ [`JustifyItemsValue::Start`]。
    SafeStart,
    /// safe end。布局 ≡ [`JustifyItemsValue::End`]。
    SafeEnd,
    /// safe center。布局 ≡ [`JustifyItemsValue::Center`]。
    SafeCenter,
    /// safe flex-start（计算值串化 `safe flow-start`）。布局 ≡ Start。
    SafeFlexStart,
    /// safe flex-end（计算值串化 `safe flow-end`）。布局 ≡ End。
    SafeFlexEnd,
    /// safe normal（css-align-3 overflow-values；布局 ≡ Normal）。
    SafeNormal,
    /// unsafe normal（布局 ≡ Normal）。
    UnsafeNormal,
    /// safe self-end（计算值保形；布局 ≡ End）。
    SafeSelfEnd,
    /// unsafe center（计算值保形；布局 ≡ Center）。
    UnsafeCenter,
    /// safe flex-start 的 unsafe 对：`unsafe flex-start`（计算值串化
    /// `unsafe flow-start`；布局 ≡ Start）。
    UnsafeFlexStart,
    /// unsafe flex-end（计算值串化 `unsafe flow-end`；布局 ≡ End）。
    UnsafeFlexEnd,
    /// safe left（计算值保形；布局 ≡ Left）。
    SafeLeft,
    /// unsafe left（计算值保形；布局 ≡ Left）。
    UnsafeLeft,
    /// unsafe right（计算值保形；布局 ≡ Right）。
    UnsafeRight,
}

/// CSS justify-self 值。
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum JustifySelfValue {
    /// auto（默认值）。
    Auto,
    /// normal。
    Normal,
    /// start。
    Start,
    /// end。
    End,
    /// center。
    Center,
    /// stretch。
    Stretch,
    /// baseline。
    Baseline,
    /// left（CSS Box Align 3 物理位置关键字，LTR 水平映射 start）。R2382。
    Left,
    /// right（CSS Box Align 3 物理位置关键字，LTR 水平映射 end）。R2382。
    Right,
    // ── 刀 k366（css-align parsing 语料钉面：justify-self 计算值全词汇，
    // legacy 仅 justify-items 文法故无 legacy 组）──
    /// self-start（计算值保形）。布局 ≡ [`JustifySelfValue::Start`]。
    SelfStart,
    /// self-end（计算值保形）。布局 ≡ [`JustifySelfValue::End`]。
    SelfEnd,
    /// flex-start（计算值串化 `flow-start`；布局 ≡ Start）。
    FlexStart,
    /// flex-end（计算值串化 `flow-end`；布局 ≡ End）。
    FlexEnd,
    /// last baseline（计算值保形；布局按 Baseline 等价回退）。
    LastBaseline,
    /// safe start。布局 ≡ Start。
    SafeStart,
    /// safe end。布局 ≡ End。
    SafeEnd,
    /// safe center。布局 ≡ Center。
    SafeCenter,
    /// safe flex-start（计算值串化 `safe flow-start`）。布局 ≡ Start。
    SafeFlexStart,
    /// safe flex-end（计算值串化 `safe flow-end`）。布局 ≡ End。
    SafeFlexEnd,
    /// safe normal（布局 ≡ Normal）。
    SafeNormal,
    /// unsafe normal（布局 ≡ Normal）。
    UnsafeNormal,
    /// safe self-end（计算值保形；布局 ≡ End）。
    SafeSelfEnd,
    /// unsafe center（计算值保形；布局 ≡ Center）。
    UnsafeCenter,
    /// unsafe flex-start（计算值串化 `unsafe flow-start`；布局 ≡ Start）。
    UnsafeFlexStart,
    /// unsafe flex-end（计算值串化 `unsafe flow-end`；布局 ≡ End）。
    UnsafeFlexEnd,
    /// safe left（计算值保形；布局 ≡ Left）。
    SafeLeft,
    /// unsafe left（计算值保形；布局 ≡ Left）。
    UnsafeLeft,
    /// unsafe right（计算值保形；布局 ≡ Right）。
    UnsafeRight,
}

/// CSS align-content 值。
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum AlignContentValue {
    /// auto。
    Auto,
    /// normal（默认值）。
    Normal,
    /// start。
    Start,
    /// end。
    End,
    /// flex-start（flex 容器 flex-relative 边：wrap-reverse 下 cross-start/end
    /// 互换，css-flexbox-1 §5.3——flex-start/flex-end 随之翻边，start/end 不翻；
    /// css-align-3 legacy 仅在非 flex 上下文与 start/end 等价）。R6921。
    FlexStart,
    /// flex-end（语义域同 [`AlignContentValue::FlexStart`]）。R6921。
    FlexEnd,
    /// center。
    Center,
    /// stretch。
    Stretch,
    /// baseline。
    Baseline,
    /// safe start（css-align-3 §overflow-values）。对齐主体溢出容器时回退 start
    /// 边对齐；`unsafe start` 与裸 `start` 同义（modifier 丢弃）。R5401。
    SafeStart,
    /// safe end。R5401。
    SafeEnd,
    /// safe flex-start。R5401。
    SafeFlexStart,
    /// safe flex-end。R5401。
    SafeFlexEnd,
    /// safe center。R5401。
    SafeCenter,
    /// unsafe center（css-align-3 §overflow-values：溢出仍居中，dy 可越出容器）。
    /// 与裸 `center` 区分——表 cell 域裸值按 safe 处理（WPT
    /// align-content-table-cell-004/005 双 oracle：unsafe center 溢出居中、
    /// bare center 回退 start）；flex converter 镜像 taffy CENTER 保持 R5401 行为。
    UnsafeCenter,
    /// unsafe end（溢出仍末边对齐）。区分语义同 [`AlignContentValue::UnsafeCenter`]。
    UnsafeEnd,
    /// space-between。
    SpaceBetween,
    /// space-around。
    SpaceAround,
    /// space-evenly。
    SpaceEvenly,
    /// last baseline（css-align-3 §4.2 baseline-position；计算值保形串化
    /// `last baseline`，布局消费方按 [`AlignContentValue::Baseline`] 等价回退）。
    /// 刀 k366（css-align parsing 语料 `last baseline` 钉面）。
    LastBaseline,
    /// unsafe flex-start（计算值串化 `unsafe flow-start`；布局 ≡ FlexStart）。
    /// 刀 k366（align-content-computed `unsafe flow-end` 钉面姊妹形）。
    UnsafeFlexStart,
    /// unsafe flex-end（计算值串化 `unsafe flow-end`；布局 ≡ FlexEnd）。刀 k366。
    UnsafeFlexEnd,
}

/// CSS empty-cells 计算值。
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum EmptyCellsComputedValue {
    /// show（默认值）— 显示空单元格边框。
    Show,
    /// hide — 隐藏空单元格边框。
    Hide,
}

/// CSS border-spacing 计算值。
#[derive(Debug, Clone, PartialEq)]
pub struct BorderSpacingComputedValue {
    /// 水平间距（px）。
    pub horizontal: f32,
    /// 垂直间距（px）。
    pub vertical: f32,
}

// rustc 1.99 移除浮点 Hash（NaN ≠ NaN / -0.0 == 0.0 违反契约）——Debug 串哈希：
// 确定性（shortest-roundtrip 跨运行稳定）含变体名与载荷文本；NaN 载荷并桶仅
// 影响 memo 命中率（非法 CSS 值），不产正确性问题。
impl std::hash::Hash for BorderSpacingComputedValue {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        std::hash::Hash::hash(&format!("{self:?}"), state);
    }
}

// ComputedStyle 结构体已拆分到 computed_style.rs
pub use super::computed_style::ComputedStyle;

#[cfg(test)]
mod tests {
    use super::*;

    /// R4133：word-separator 判定（CSS Text 3 §8.1）——U+0020 与 U+00A0 是
    /// word-separator，word-spacing 应作用于二者；普通字符与 tab 不是。
    /// driving: WPT css/CSS2/text word-spacing-characters-001（nbsp 对应用）。
    #[test]
    fn test_is_word_separator() {
        assert!(is_word_separator(' '), "U+0020 是 word-separator");
        assert!(is_word_separator('\u{00A0}'), "U+00A0 nbsp 是 word-separator");
        assert!(!is_word_separator('\t'), "tab 不是 word-separator（ZW 渲为 tab stop）");
        assert!(!is_word_separator('a'), "普通字母不是 word-separator");
    }

    /// R2239/R2299：contain:size 标志判定——Size/Strict/Custom(FLAG_SIZE) 含 size containment；
    /// Content（layout+paint+style，**不含** size）/Layout/Style/Paint/None 不含。
    /// CSS Containment §2：strict=size+layout+paint+style（含 size），content=layout+paint+style（不含）。
    /// driving: WPT css-contain contain-size-* / contain-strict-* / contain-content-*。
    #[test]
    fn test_contain_has_size() {
        assert!(ContainComputedValue::Size.has_size(), "Size 须含 size");
        assert!(
            ContainComputedValue::Strict.has_size(),
            "Strict 须含 size（size+layout+paint+style）"
        );
        assert!(
            ContainComputedValue::Custom(ContainComputedValue::FLAG_SIZE).has_size(),
            "Custom(FLAG_SIZE) 须含 size"
        );
        assert!(
            ContainComputedValue::Custom(ContainComputedValue::FLAG_SIZE | ContainComputedValue::FLAG_LAYOUT)
                .has_size(),
            "Custom(SIZE|LAYOUT) 须含 size"
        );
        assert!(!ContainComputedValue::None.has_size(), "None 不含 size");
        assert!(
            !ContainComputedValue::Content.has_size(),
            "Content 不含 size（仅 layout+paint+style）"
        );
        assert!(!ContainComputedValue::Layout.has_size(), "Layout 不含 size");
        assert!(!ContainComputedValue::Paint.has_size(), "Paint 不含 size");
        assert!(
            !ContainComputedValue::Custom(ContainComputedValue::FLAG_LAYOUT).has_size(),
            "Custom(LAYOUT) 不含 size"
        );
    }

    /// R2240：contain:layout 标志判定——Layout/Strict/Content/Custom(FLAG_LAYOUT) 含 layout
    /// containment；None/Size/Style/Paint 不含。Strict=layout+style+paint、Content 含 layout。
    /// driving: WPT css-contain contain-layout-formatting-context-*（float/margin BFC 隔离）。
    #[test]
    fn test_contain_has_layout() {
        assert!(ContainComputedValue::Layout.has_layout(), "Layout 须含 layout");
        assert!(
            ContainComputedValue::Strict.has_layout(),
            "Strict 须含 layout（layout+style+paint）"
        );
        assert!(ContainComputedValue::Content.has_layout(), "Content 须含 layout");
        assert!(
            ContainComputedValue::Custom(ContainComputedValue::FLAG_LAYOUT).has_layout(),
            "Custom(FLAG_LAYOUT) 须含 layout"
        );
        assert!(
            ContainComputedValue::Custom(ContainComputedValue::FLAG_LAYOUT | ContainComputedValue::FLAG_PAINT)
                .has_layout(),
            "Custom(LAYOUT|PAINT) 须含 layout"
        );
        assert!(!ContainComputedValue::None.has_layout(), "None 不含 layout");
        assert!(!ContainComputedValue::Size.has_layout(), "Size 不含 layout");
        assert!(!ContainComputedValue::Style.has_layout(), "Style 不含 layout");
        assert!(!ContainComputedValue::Paint.has_layout(), "Paint 不含 layout");
        assert!(
            !ContainComputedValue::Custom(ContainComputedValue::FLAG_PAINT).has_layout(),
            "Custom(FLAG_PAINT) 不含 layout"
        );
    }

    /// R2240：contain:paint 标志判定——Paint/Strict/Content/Custom(FLAG_PAINT) 含 paint
    /// containment；None/Size/Style/Layout 不含。Strict/Content 均含 paint。
    /// driving: WPT css-contain contain-paint-formatting-context-*（BFC 隔离部分）。
    #[test]
    fn test_contain_has_paint() {
        assert!(ContainComputedValue::Paint.has_paint(), "Paint 须含 paint");
        assert!(
            ContainComputedValue::Strict.has_paint(),
            "Strict 须含 paint（layout+style+paint）"
        );
        assert!(ContainComputedValue::Content.has_paint(), "Content 须含 paint");
        assert!(
            ContainComputedValue::Custom(ContainComputedValue::FLAG_PAINT).has_paint(),
            "Custom(FLAG_PAINT) 须含 paint"
        );
        assert!(
            ContainComputedValue::Custom(ContainComputedValue::FLAG_LAYOUT | ContainComputedValue::FLAG_PAINT)
                .has_paint(),
            "Custom(LAYOUT|PAINT) 须含 paint"
        );
        assert!(!ContainComputedValue::None.has_paint(), "None 不含 paint");
        assert!(!ContainComputedValue::Size.has_paint(), "Size 不含 paint");
        assert!(!ContainComputedValue::Style.has_paint(), "Style 不含 paint");
        assert!(!ContainComputedValue::Layout.has_paint(), "Layout 不含 paint");
        assert!(
            !ContainComputedValue::Custom(ContainComputedValue::FLAG_LAYOUT).has_paint(),
            "Custom(FLAG_LAYOUT) 不含 paint"
        );
    }
}
