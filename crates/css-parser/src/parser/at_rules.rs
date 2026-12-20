//! CSS 解析器 @规则消费方法（从 `mod.rs` 抽出，run-rules §5 文件大小控制）。
//!
//! 涵盖 `@font-face` / `@page` / `@property` / `@counter-style` / `@keyframes` / `@layer`
//! / `@import` / `@supports` / `@container` 等 at-rule 的解析。`impl Parser` 拆分跨文件：
//! 本模块为 `parser` 的子模块，故可访问 `Parser` 的私有字段/方法（Rust 隐私按模块树）；
//! `pub(super)` 等价原「parser 模块私有」语义，供 `mod.rs`（父）调用。

use super::Parser;
use super::function_prelude::{parse_bare_type_spec, tokens_text_cssom, trim_ws_tokens};
use super::helpers::*;
use super::mixins::Mx;
use crate::ast::*;
use crate::tokenizer::Token;
use crate::values::types::FontStyleValue;

impl<'a> Parser<'a> {
    /// 消耗 @规则。
    pub(super) fn consume_at_rule(&mut self, name: String, mx: Mx) -> AtRule {
        self.skip_whitespace();

        // 收集前导部分。跟踪 `()`/`[]`（含 Function token 隐含的 `(`）嵌套：depth>0 时
        // 块内的 `;`/`{`/`}` 不作终止符（CSS Syntax L3 consume_a_qualified_rule / consume_an_at_rule
        // 「observing nesting」）。`}` 在 depth==0 时是外层块结束，不消耗（让调用方识别）——
        // 旧实现把 `}` 收进 prelude 会吞掉外层块的闭合，driving: matching-brackets-001
        // `@foo ] } ) ...`（@media 内畸形 @foo，`}` 应闭 @media 而非进 @foo prelude）。
        let mut prelude = String::new();
        let mut group_depth: i32 = 0;
        loop {
            match self.peek() {
                Token::Semicolon if group_depth == 0 => {
                    self.advance();
                    return AtRule {
                        name,
                        prelude: prelude.trim().to_string(),
                        body: AtRuleBody::Statement,
                    };
                }
                Token::LBrace if group_depth == 0 => {
                    self.advance();
                    let rules = self.consume_rules_until_rbrace(mx);
                    self.skip_whitespace();
                    if matches!(self.peek(), Token::RBrace) {
                        self.advance();
                    }
                    return AtRule {
                        name,
                        prelude: prelude.trim().to_string(),
                        body: AtRuleBody::Block(rules),
                    };
                }
                Token::RBrace if group_depth == 0 => {
                    // 外层块结束：不消耗 `}`，返回（让外层 consume_declaration_block / @media
                    // body 循环识别）。prelude 为已收集部分（可能为畸形 at-rule 语句）。
                    return AtRule {
                        name,
                        prelude: prelude.trim().to_string(),
                        body: AtRuleBody::Statement,
                    };
                }
                Token::Eof => {
                    return AtRule {
                        name,
                        prelude: prelude.trim().to_string(),
                        body: AtRuleBody::Statement,
                    };
                }
                Token::Function(_) | Token::LParen | Token::LBracket => {
                    group_depth += 1;
                    prelude.push_str(&format!("{}", self.peek()));
                    self.advance();
                }
                Token::RParen | Token::RBracket => {
                    group_depth = (group_depth - 1).max(0);
                    prelude.push_str(&format!("{}", self.peek()));
                    self.advance();
                }
                Token::Whitespace => {
                    prelude.push(' ');
                    self.advance();
                }
                _ => {
                    prelude.push_str(&format!("{}", self.peek()));
                    self.advance();
                }
            }
        }
    }

    /// 消耗 @font-face 规则。
    ///
    /// 格式：`@font-face { font-family: "X"; src: url("X.woff") format("woff"); }`
    /// body 是声明块（非嵌套样式规则），用 `consume_declaration_block` 解析，
    /// 提取 `font-family`（族名，去引号）与 `src`（所有 url()，按出现顺序）。
    pub(super) fn consume_font_face_rule(&mut self) -> Option<FontFaceRule> {
        self.skip_whitespace();
        // @font-face 无 prelude，必须直接是 `{`
        if !matches!(self.peek(), Token::LBrace) {
            // 非 `{`：跳到 `;` 或 `}`，返回 None 让上层丢弃
            while !matches!(self.peek(), Token::Semicolon | Token::Eof) {
                self.advance();
            }
            if matches!(self.peek(), Token::Semicolon) {
                self.advance();
            }
            return None;
        }
        self.advance(); // {

        let declarations = self.consume_declaration_block();

        self.skip_whitespace();
        if matches!(self.peek(), Token::RBrace) {
            self.advance();
        }

        let mut family = String::new();
        let mut sources: Vec<String> = Vec::new();
        let mut weight: Option<u16> = None;
        let mut style: Option<FontStyleValue> = None;
        let mut stretch: Option<f32> = None;
        let mut size_adjust: Option<f32> = None;
        let mut feature_settings = crate::values::FontFeatureSettingsValue::Normal;
        let mut variation_settings = crate::values::FontVariationSettingsValue::Normal;
        let mut unicode_ranges = Vec::new();
        for decl in &declarations {
            if decl.property.eq_ignore_ascii_case("font-family") {
                let raw = decl.value.trim();
                // css-fonts-4 §font-family-desc：unquoted generic family keyword
                // 形描述符 → 整条 @font-face 规则无效（generic 族不可被页面
                // 重定义；quoted 字串名合法，可创建与 keyword 同名的字体）。
                // https://drafts.csswg.org/css-fonts-4/#descdef-font-family
                if Self::is_unquoted_generic_family_keyword(raw) {
                    return None;
                }
                family = strip_css_quotes(raw);
            } else if decl.property.eq_ignore_ascii_case("src") {
                for url in extract_urls_from_src(&decl.value) {
                    sources.push(url);
                }
                // css-fonts-4 §src-desc：local() 为合法源形——local-only face
                // 不得整条丢弃（此前只认 url() 载荷，静态 local src 页
                // at-font-face-descriptors 88F wholesale 形）。源项保
                // `local(…)` 原样形入 sources（`local(` 前缀判别约定，
                // css_wire 串化侧同约定回拼）。
                // https://drafts.csswg.org/css-fonts-4/#descdef-font-face-src
                for local in extract_local_sources_from_src(&decl.value) {
                    sources.push(local);
                }
            } else if decl.property.eq_ignore_ascii_case("font-weight") {
                // css-fonts-4 描述符 cascade：invalid 声明弃行、合法前写保留
                //（解析失败 None 不覆盖——`font-weight: 300; font-weight:
                // random(500, 900)` 后读回 300；wptfyi-css 刀 FONT-2：
                // random-in-descriptors 4 键＋sibling-function-descriptors
                // 2 键 readback 门）。
                if let Some(w) = Self::parse_font_face_weight(&decl.value) {
                    weight = Some(w);
                }
            } else if decl.property.eq_ignore_ascii_case("font-style") {
                if let Some(s) = Self::parse_font_face_style(&decl.value) {
                    style = Some(s);
                }
            } else if decl.property.eq_ignore_ascii_case("font-stretch") {
                if let Some(s) = crate::values::parse_font_stretch(&decl.value) {
                    stretch = Some(s);
                }
            } else if decl.property.eq_ignore_ascii_case("size-adjust") {
                if let Some(s) = Self::parse_font_face_size_adjust(&decl.value) {
                    size_adjust = Some(s);
                }
            } else if decl.property.eq_ignore_ascii_case("font-feature-settings")
                && let Some(parsed) = crate::values::parse_font_feature_settings(&decl.value)
            {
                feature_settings = parsed;
            } else if decl.property.eq_ignore_ascii_case("font-variation-settings")
                && let Some(parsed) = crate::values::parse_font_variation_settings(&decl.value)
            {
                variation_settings = parsed;
            } else if decl.property.eq_ignore_ascii_case("unicode-range") {
                unicode_ranges = Self::parse_font_face_unicode_ranges(&decl.value).unwrap_or_default();
            }
        }

        // css-fonts-4 §font-face-rule：CSSOM 枚举面只要求 font-family 有效——
        // 无 src 的 face 保留（字体加载面消费空 sources 恒无操作；wptfyi-css
        // 刀 FONT-2：random-in-descriptors rules[1]/sibling-function-descriptors
        // font_face_rules undefined＝此前 sources.is_empty() 整条弃实锤）。
        // https://drafts.csswg.org/css-fonts-4/#font-face-rule
        if family.is_empty() {
            return None;
        }

        Some(FontFaceRule {
            family,
            sources,
            weight,
            style,
            stretch,
            size_adjust,
            feature_settings,
            variation_settings,
            unicode_ranges,
        })
    }

    /// 消耗 `@font-palette-values` 规则（css-fonts-4 §font-palette-values）。
    /// driving: wptfyi-css 刀 FONT-2（random-in-descriptors 2 键＋
    /// sibling-function-descriptors 2 键 basePalette/overrideColors CSSOM
    /// 读回门——此前走 generic at-rule 臂，块体声明全丢＝wire 无物化源）。
    ///
    /// 格式：`@font-palette-values --foo { font-family: my-font; base-palette: 3;
    /// override-colors: 1 green; }`。prelude 须为 custom ident（`--` 前缀）。
    /// 描述符首写胜（invalid 弃行——同 [`Self::consume_font_face_rule`]
    /// FONT-2 弃行语义）。块体恒消耗到闭合（未知描述符弃行不弃规则）。
    /// https://drafts.csswg.org/css-fonts-4/#font-palette-values-rule
    pub(super) fn consume_font_palette_values_rule(&mut self) -> Option<FontPaletteValuesRule> {
        self.skip_whitespace();
        // prelude custom ident 门：`--` 前缀（css-fonts-4 §font-palette-values
        // name 为 <custom-ident>；畸形 → None 走 skip_malformed_qualified_rule）。
        let name = match self.peek().clone() {
            Token::Ident(n) if n.starts_with("--") => {
                self.advance();
                n
            }
            _ => return None,
        };

        self.skip_whitespace();
        if !matches!(self.peek(), Token::LBrace) {
            while !matches!(self.peek(), Token::Semicolon | Token::Eof) {
                self.advance();
            }
            if matches!(self.peek(), Token::Semicolon) {
                self.advance();
            }
            return None;
        }
        self.advance(); // {

        let declarations = self.consume_declaration_block();

        self.skip_whitespace();
        if matches!(self.peek(), Token::RBrace) {
            self.advance();
        }

        // 描述符首写胜（css-fonts-4 描述符 cascade——invalid 弃行、合法前写
        // 保留；`base-palette: 3; base-palette: random(10, 30)` 读回 "3"）。
        let mut font_family: Option<String> = None;
        let mut base_palette: Option<String> = None;
        let mut override_colors: Option<String> = None;
        for decl in &declarations {
            match decl.property.to_ascii_lowercase().as_str() {
                "font-family" if font_family.is_none() => {
                    font_family = Some(decl.value.trim().to_string());
                }
                "base-palette" if base_palette.is_none() => {
                    base_palette = Some(decl.value.trim().to_string());
                }
                "override-colors" if override_colors.is_none() => {
                    override_colors = Some(decl.value.trim().to_string());
                }
                _ => {}
            }
        }

        Some(FontPaletteValuesRule {
            name,
            font_family,
            base_palette,
            override_colors,
        })
    }

    /// @font-face `font-family` 描述符 unquoted generic family keyword 判定
    ///（quoted 字串名不命中——css-fonts-4 允许创建与 keyword 同名的字体）。
    /// 集成员与 layout-engine `GENERIC_FAMILIES`/painter 侧同型
    ///（css-fonts-4 §generic-family-keywords 全集）。
    /// https://drafts.csswg.org/css-fonts-4/#descdef-font-family
    fn is_unquoted_generic_family_keyword(value: &str) -> bool {
        if value.starts_with('"') || value.starts_with('\'') {
            return false;
        }
        const GENERIC_FAMILIES: [&str; 13] = [
            "serif",
            "sans-serif",
            "monospace",
            "cursive",
            "fantasy",
            "system-ui",
            "ui-serif",
            "ui-sans-serif",
            "ui-monospace",
            "ui-rounded",
            "emoji",
            "math",
            "fangsong",
        ];
        GENERIC_FAMILIES
            .iter()
            .any(|generic| value.eq_ignore_ascii_case(generic))
    }

    /// 解析 CSS Fonts `size-adjust` descriptor 为字号缩放因子。
    fn parse_font_face_size_adjust(value: &str) -> Option<f32> {
        // https://drafts.csswg.org/css-fonts-5/#descdef-font-face-size-adjust
        let percentage = value.trim().strip_suffix('%')?.trim().parse::<f32>().ok()?;
        (percentage.is_finite() && percentage >= 0.0).then_some(percentage / 100.0)
    }

    /// 解析 CSS Fonts `unicode-range` descriptor 为闭区间。
    fn parse_font_face_unicode_ranges(value: &str) -> Option<Vec<(u32, u32)>> {
        // https://drafts.csswg.org/css-fonts-4/#unicode-range-desc
        let mut ranges = Vec::new();
        for item in value.split(',') {
            let item = item.trim();
            let body = item.strip_prefix("U+").or_else(|| item.strip_prefix("u+"))?;
            let (start, end) = if body.contains('?') {
                if body.len() > 6 || body.chars().any(|ch| !ch.is_ascii_hexdigit() && ch != '?') {
                    return None;
                }
                let start = u32::from_str_radix(&body.replace('?', "0"), 16).ok()?;
                let end = u32::from_str_radix(&body.replace('?', "F"), 16).ok()?;
                (start, end)
            } else if let Some((start, end)) = body.split_once('-') {
                (u32::from_str_radix(start, 16).ok()?, u32::from_str_radix(end, 16).ok()?)
            } else {
                let value = u32::from_str_radix(body, 16).ok()?;
                (value, value)
            };
            if start > end || end > 0x10_FFFF {
                return None;
            }
            ranges.push((start, end));
        }
        (!ranges.is_empty()).then_some(ranges)
    }

    /// 消耗 `@font-feature-values <family># { ... }`。
    ///
    /// 内层六类 at-rule 的 body 是 alias 声明块，不是样式规则列表，因此必须在此专门消费。
    /// https://drafts.csswg.org/css-fonts-4/#font-feature-values
    pub(super) fn consume_font_feature_values_rule(&mut self) -> Option<FontFeatureValuesRule> {
        self.skip_whitespace();
        let mut families = Vec::new();
        let mut current_family = String::new();
        let mut quoted_family = false;
        loop {
            match self.peek().clone() {
                Token::Ident(name) if !quoted_family => {
                    // css-fonts-4 §font-feature-values 族名列表：通配 family 关键字
                    // 不能作未引号族名（引号形 "serif" 是合法自定义族——String 分支
                    // 不受限）；`--` 前缀 custom-ident 同拒（wpt
                    // test_font_feature_values_parsing family-names 段 invalid 形钉）。
                    // https://drafts.csswg.org/css-fonts-4/#generic-family-value
                    if Self::is_generic_family_keyword(&name) || name.starts_with("--") {
                        return None;
                    }
                    if !current_family.is_empty() {
                        current_family.push(' ');
                    }
                    current_family.push_str(&name);
                    self.advance();
                }
                Token::String(name) if current_family.is_empty() => {
                    current_family = name;
                    quoted_family = true;
                    self.advance();
                }
                Token::Comma if !current_family.is_empty() => {
                    families.push(std::mem::take(&mut current_family));
                    quoted_family = false;
                    self.advance();
                }
                Token::Whitespace | Token::Comment(_) => self.advance(),
                Token::LBrace if !current_family.is_empty() => {
                    families.push(current_family);
                    self.advance();
                    break;
                }
                _ => return None,
            }
        }

        let mut definitions = Vec::new();
        loop {
            self.skip_whitespace();
            match self.peek().clone() {
                Token::RBrace => {
                    self.advance();
                    break;
                }
                Token::Eof => break,
                Token::AtKeyword(name) => {
                    self.advance();
                    let Some(kind) = Self::font_feature_value_kind(&name) else {
                        let _ = self.consume_at_rule(name, None);
                        continue;
                    };
                    self.skip_whitespace();
                    if !matches!(self.peek(), Token::LBrace) {
                        // 畸形嵌套值 at-rule（`@styleset;`/`@styleset abc;`）：整条
                        // FFV 规则不因此失败——与未知 at-rule 同路吞到 `;`/块尾
                        //（css-syntax-3 §consume-an-at-rule 错误恢复；wpt
                        // test_font_feature_values_parsing serializationNoValueDefn
                        // 形钉：规则存活、仅值定义缺失）。
                        let _ = self.consume_at_rule(name, None);
                        continue;
                    }
                    self.advance();
                    // 值名 custom-ident 大小写显著（`Håkon` ≠ `håkon`）——消费窗口
                    // 置保形门，出窗恢复 keyword 归一小写默认。
                    self.preserve_decl_case = true;
                    let declarations = self.consume_declaration_block();
                    self.preserve_decl_case = false;
                    self.skip_whitespace();
                    if matches!(self.peek(), Token::RBrace) {
                        self.advance();
                    }
                    for declaration in declarations {
                        if let Some(values) = Self::parse_font_feature_value_numbers(kind, &declaration.value) {
                            definitions.push(FontFeatureValueDefinition {
                                kind,
                                name: declaration.property,
                                values,
                            });
                        }
                    }
                }
                _ => {
                    // 裸 junk token 逐个推进；块形 junk（`styleset { blah: 1 }`
                    // 无 @ 前缀）整体吞匹配块——逐 token 推进会把块内 `}` 误认
                    // 外层闭合提前截断规则，吞掉后随合法值 at-rule（wpt
                    // surrounding 段钉：invalid 块不吞后随 `@ornaments` 块）。
                    if matches!(self.peek(), Token::LBrace) {
                        self.advance();
                        let mut junk_depth = 1;
                        while junk_depth > 0 && !matches!(self.peek(), Token::Eof) {
                            match self.peek() {
                                Token::LBrace => junk_depth += 1,
                                Token::RBrace => junk_depth -= 1,
                                _ => {}
                            }
                            self.advance();
                        }
                    } else {
                        self.advance();
                    }
                }
            }
        }

        Some(FontFeatureValuesRule { families, definitions })
    }

    fn font_feature_value_kind(name: &str) -> Option<FontFeatureValueKind> {
        match name.to_ascii_lowercase().as_str() {
            "stylistic" => Some(FontFeatureValueKind::Stylistic),
            "styleset" => Some(FontFeatureValueKind::Styleset),
            "character-variant" => Some(FontFeatureValueKind::CharacterVariant),
            "swash" => Some(FontFeatureValueKind::Swash),
            "ornaments" => Some(FontFeatureValueKind::Ornaments),
            "annotation" => Some(FontFeatureValueKind::Annotation),
            _ => None,
        }
    }

    fn parse_font_feature_value_numbers(kind: FontFeatureValueKind, value: &str) -> Option<Vec<u32>> {
        let values: Vec<u32> = value
            .split_whitespace()
            .map(str::parse)
            .collect::<Result<_, _>>()
            .ok()?;
        // css-fonts-4 §font-feature-values：值定义为非负整数字面（负/小数/单位/
        // 函数形已由 u32 解析拒）；上限仅在**个数**——styleset ≤20、
        // character-variant ≤2、其余恰 1。wpt test_font_feature_values_parsing
        // 「values ignored when used」段钉 `0`/`111`/`120 124`/19 值列表均存活
        //（逐值 ≤99 旧门误杀），「limits on number of values」段钉个数上限。
        let valid = match kind {
            FontFeatureValueKind::Styleset => !values.is_empty() && values.len() <= 20,
            FontFeatureValueKind::CharacterVariant => (1..=2).contains(&values.len()),
            _ => values.len() == 1,
        };
        valid.then_some(values)
    }

    /// css-fonts-4 `<generic-family>` 关键字集合（ASCII 大小写不敏感）——
    /// @font-feature-values 未引号族名拒收集。
    fn is_generic_family_keyword(name: &str) -> bool {
        matches!(
            name.to_ascii_lowercase().as_str(),
            "serif"
                | "sans-serif"
                | "cursive"
                | "fantasy"
                | "monospace"
                | "system-ui"
                | "ui-serif"
                | "ui-sans-serif"
                | "ui-monospace"
                | "ui-rounded"
                | "math"
        )
    }

    /// 解析 `@font-face` 的 `font-weight` 描述符为绝对权重（R2417 font-weight matching）。
    ///
    /// `normal`→400、`bold`→700、数字（100-900）原值；`lighter`/`bolder`（相对，@font-face
    /// 描述符无父上下文）或无法识别 → `None`（调用方视为 normal/400，不构粗体键）。
    pub(super) fn parse_font_face_weight(value: &str) -> Option<u16> {
        let v = value.trim();
        if v.eq_ignore_ascii_case("normal") {
            return Some(400);
        }
        if v.eq_ignore_ascii_case("bold") {
            return Some(700);
        }
        let n: u16 = v.parse().ok()?;
        (100..=900).contains(&n).then_some(n)
    }

    /// 解析 `@font-face` 的 `font-style` 描述符（R2493 font-style matching）。
    ///
    /// `normal`→Normal、`italic`→Italic、`oblique`（含可选角度，匹配视为 italic）→Oblique(None)；
    /// 无法识别 → `None`（调用方视为 normal/upright，不构 italic 键）。
    pub(super) fn parse_font_face_style(value: &str) -> Option<FontStyleValue> {
        let v = value.trim();
        if v.eq_ignore_ascii_case("normal") {
            return Some(FontStyleValue::Normal);
        }
        if v.eq_ignore_ascii_case("italic") {
            return Some(FontStyleValue::Italic);
        }
        // `oblique` 或 `oblique <angle>`：匹配视为 italic，角度当前忽略（无须精确）。
        if starts_with_oblique_token(&v.to_ascii_lowercase()) {
            return Some(FontStyleValue::Oblique(None));
        }
        None
    }

    /// 消耗 @page 规则（CSS Paged Media）。
    ///
    /// 格式：`@page { size: A4; margin: 2cm; }`（prelude 可为命名页 `:first` / `name`，
    /// 当前忽略——仅消费 body 声明块提取 `size` 描述符）。
    /// body 是声明块（同 @font-face），用 `consume_declaration_block` 解析，
    /// 提取 `size` 描述符并经 `resolve_page_size_px` 解析为像素 `(width, height)`。
    pub(super) fn consume_page_rule(&mut self) -> Option<PageRule> {
        self.skip_whitespace();
        // 跳过 prelude（命名页 / `:first` 等）直到 `{` / `;` / EOF。
        while !matches!(self.peek(), Token::LBrace | Token::Semicolon | Token::Eof) {
            self.advance();
        }
        if !matches!(self.peek(), Token::LBrace) {
            // 非 `{`（如 `@page :first;` 语句形式）：吞 `;`，无 body → 无 size。
            if matches!(self.peek(), Token::Semicolon) {
                self.advance();
            }
            return Some(PageRule {
                size: None,
                margin: None,
            });
        }
        self.advance(); // {

        let declarations = self.consume_declaration_block();

        self.skip_whitespace();
        if matches!(self.peek(), Token::RBrace) {
            self.advance();
        }

        // 提取首个有效 `size` 描述符（CSS 规范：后声明优先，但 @page size 单一语义，
        // 取首个有效即可）。
        let mut size: Option<(f32, f32)> = None;
        let mut margin: Option<(f32, f32, f32, f32)> = None;
        for decl in &declarations {
            if decl.property.eq_ignore_ascii_case("size") && size.is_none() {
                if let Some(resolved) = resolve_page_size_px(&decl.value) {
                    size = Some(resolved);
                }
            } else if decl.property.eq_ignore_ascii_case("margin") && margin.is_none() {
                if let Some(resolved) = resolve_page_margin_px(&decl.value) {
                    margin = Some(resolved);
                }
            }
        }

        Some(PageRule { size, margin })
    }

    /// 消耗 `@property` 规则（CSS Properties and Values API Level 1）。
    ///
    /// 格式：`@property --foo { syntax: "<color>"; inherits: false; initial-value: #c0ffee; }`
    /// prelude 必须是自定义属性名（以 `--` 起始的标识符）；body 是描述符声明块
    /// （`syntax` / `inherits` / `initial-value`），用 `consume_declaration_block` 解析。
    /// 名称非法（非 `--` 起始）或块缺失 → 返回 None（上层做畸形恢复，消费残余 extent）。
    /// 消耗 @position-try 规则。
    ///
    /// 格式：`@position-try --pf { top: 10px; left: anchor(right); }`
    /// prelude 为 custom ident（`--` 前缀，tokenizer 已解码转义）；块体按声明级
    /// 解析（css-anchor-position-1 §at-ruledef-position-try：描述符语法校验归
    /// CSSOM/cascade 面，解析层保留全量声明原文序）。无名/非 `{` 形返回 None
    /// 由上层丢弃（残余 extent 消耗语义同 @font-face 臂）。
    pub(super) fn consume_position_try_rule(&mut self) -> Option<PositionTryRule> {
        self.skip_whitespace();
        // prelude：块名（custom ident，`--foo` 整体为单个 Ident token）。
        let name = match self.peek().clone() {
            Token::Ident(s) if s.starts_with("--") => {
                self.advance();
                s
            }
            _ => return None,
        };

        self.skip_whitespace();
        if !matches!(self.peek(), Token::LBrace) {
            // 非 `{`（如 `@position-try --pf;` 语句形式）：返回 None，上层消费残余。
            return None;
        }
        self.advance(); // {

        let declarations = self.consume_declaration_block();

        self.skip_whitespace();
        if matches!(self.peek(), Token::RBrace) {
            self.advance();
        }

        Some(PositionTryRule { name, declarations })
    }

    pub(super) fn consume_property_rule(&mut self) -> Option<PropertyRule> {
        self.skip_whitespace();
        // prelude：自定义属性名（`--foo` 整体为单个 Ident token；§at-property-rule
        // 名须 <custom-property-name>——`foo`/`-foo` 非法规则整体丢弃，corpus
        // 'Invalid property name does not parse' 钉）。
        let name = match self.peek().clone() {
            Token::Ident(s) if s.starts_with("--") => {
                self.advance();
                s
            }
            _ => {
                // prelude 期失败 = extent 未消费——吞掉本条 at-rule 残余
                //（prelude + {...} 块/`;` 语句边界）再返 None，防残余被按
                // qualified rule 二次解析泄漏成 style rule（cssRules 多出幽灵条目）。
                self.skip_malformed_qualified_rule();
                return None;
            }
        };

        self.skip_whitespace();
        if !matches!(self.peek(), Token::LBrace) {
            // 非 `{`（如 `@property --foo;` 语句形式）：消费到语句边界再返 None。
            self.skip_malformed_qualified_rule();
            return None;
        }
        self.advance(); // {

        let declarations = self.consume_declaration_block();

        self.skip_whitespace();
        if matches!(self.peek(), Token::RBrace) {
            self.advance();
        }

        let mut syntax = String::new();
        let mut inherits_seen = false;
        let mut inherits_raw = String::new();
        let mut initial_value: Option<String> = None;
        for decl in &declarations {
            if decl.property.eq_ignore_ascii_case("syntax") && syntax.is_empty() {
                syntax = decl.value.trim().to_string();
            } else if decl.property.eq_ignore_ascii_case("inherits") && !inherits_seen {
                // 取首个 inherits 描述符（@property 单一语义）。
                inherits_seen = true;
                inherits_raw = decl.value.trim().to_string();
            } else if decl.property.eq_ignore_ascii_case("initial-value") && initial_value.is_none() {
                initial_value = Some(decl.value.trim().to_string());
            }
        }

        // 描述符有效门（css-properties-values-api-1 §at-property-rule：syntax/inherits
        // 为必需描述符、initial-value 非 universal 必需且须 computationally independent
        // ——无效规则整体丢弃，corpus at-property.html 'Rule not applied'/'makes the
        // @property rule invalid' 钉面；刀 ATP）。校验细节见 property_validate。
        // https://drafts.css-houdini.org/css-properties-values-api-1/
        let syntax_content = super::property_validate::validate_syntax_declaration(&syntax)?;
        let inherits = if inherits_seen {
            super::property_validate::validate_inherits_declaration(&inherits_raw)?
        } else {
            // inherits 为必需描述符（§at-property-rule）——缺失即规则无效。
            return None;
        };
        if !super::property_validate::validate_initial_gate(&syntax_content, initial_value.as_deref()) {
            return None;
        }

        Some(PropertyRule {
            name,
            syntax,
            inherits,
            initial_value,
        })
    }

    /// 消耗 `@counter-style` 规则（CSS Counter Styles 3 §3）。driving: R2392。
    ///
    /// 格式：`@counter-style <name> { system: cyclic; symbols: "a" "b"; suffix: ") "; }`
    /// prelude = 计数器名（单个 Ident）；body = 描述符声明块。解析 `system`/`symbols`/
    /// `prefix`/`suffix`/`fallback` 为类型化字段。无名 / 无 `{` → None（上层畸形恢复）。
    /// 非法 system/symbols 不足 → None（at-rule 无效，整体丢弃）。
    pub(super) fn consume_counter_style_rule(&mut self) -> Option<CounterStyleRule> {
        self.skip_whitespace();
        // prelude：计数器名（单个 Ident，CSS Counter Styles 3 §3.1：`<custom-ident>`）。
        let name = match self.peek().clone() {
            Token::Ident(s) => {
                self.advance();
                if !is_valid_counter_style_rule_name(&s) {
                    return None;
                }
                s
            }
            _ => return None,
        };

        self.skip_whitespace();
        if !matches!(self.peek(), Token::LBrace) {
            // 非 `{`（语句形式）：返回 None，上层消费残余。
            return None;
        }
        self.advance(); // {

        let declarations = self.consume_declaration_block();

        self.skip_whitespace();
        if matches!(self.peek(), Token::RBrace) {
            self.advance();
        }

        // 收集描述符（后声明覆盖前者——CSS @rule 描述符语义）。
        let mut system: Option<String> = None;
        let mut symbols_raw: Option<String> = None;
        let mut additive_raw: Option<String> = None;
        let mut prefix: Option<String> = None;
        let mut suffix: Option<String> = None;
        let mut fallback: Option<String> = None;
        let mut range_raw: Option<String> = None;
        let mut negative: Option<(String, String)> = None;
        let mut pad: Option<(i32, String)> = None;
        for decl in &declarations {
            match decl.property.to_ascii_lowercase().as_str() {
                "system" if system.is_none() => system = Some(decl.value.trim().to_string()),
                "symbols" if symbols_raw.is_none() => symbols_raw = Some(decl.value.trim().to_string()),
                "additive-symbols" if additive_raw.is_none() => additive_raw = Some(decl.value.trim().to_string()),
                "prefix" if prefix.is_none() => prefix = parse_counter_affix_symbol(decl.value.trim()),
                "suffix" if suffix.is_none() => suffix = parse_counter_affix_symbol(decl.value.trim()),
                "fallback" if fallback.is_none() => fallback = parse_counter_style_name_reference(decl.value.trim()),
                "range" if range_raw.is_none() => range_raw = Some(decl.value.trim().to_string()),
                "negative" if negative.is_none() => negative = parse_counter_negative(decl.value.trim()),
                "pad" if pad.is_none() => pad = parse_counter_pad(decl.value.trim()),
                _ => {}
            }
        }

        // 解析 system（缺省 symbolic；CSS Counter Styles 3 §3.1.4）。
        let system = parse_counter_system(system.as_deref())?;
        // 解析 symbols（逐个去引号/按空白切分）。
        let symbols: Vec<String> = symbols_raw.as_deref().map(split_counter_symbols).unwrap_or_default();
        // 解析 additive-symbols（`<integer> && <symbol>` 对，按 weight 降序）。
        let additive_symbols: Vec<(i32, String)> = match additive_raw.as_deref() {
            Some(value) => parse_counter_additive_symbols(value)?,
            None => Vec::new(),
        };
        // 解析 range（`[lower upper]` 对；`infinite`→i32 边界）。
        let range: Option<Vec<(i32, i32)>> = range_raw.as_deref().and_then(parse_counter_range);

        // https://drafts.csswg.org/css-counter-styles-3/#counter-style-system
        // extends 无需 symbols（继承）；非 additive 系统须 ≥1 symbol；alphabetic/numeric
        // 须 ≥2 symbols；additive 须有 ≥1 additive-symbols 对。
        if matches!(system, CounterSystem::Extends(_)) && (symbols_raw.is_some() || additive_raw.is_some()) {
            return None;
        }
        if matches!(system, CounterSystem::Additive) && additive_symbols.is_empty() {
            return None;
        }
        if !matches!(system, CounterSystem::Extends(_) | CounterSystem::Additive) && symbols.is_empty() {
            return None;
        }
        if matches!(system, CounterSystem::Alphabetic | CounterSystem::Numeric) && symbols.len() < 2 {
            return None;
        }

        Some(CounterStyleRule {
            name,
            system,
            symbols,
            additive_symbols,
            prefix: prefix.unwrap_or_default(),
            // suffix 缺省 = ". "（period + space）；显式描述符（含空串）已覆盖。
            suffix: suffix.unwrap_or_else(|| ". ".to_string()),
            fallback: fallback.unwrap_or_else(|| "decimal".to_string()),
            range,
            negative: negative.unwrap_or_else(|| ("-".to_string(), String::new())),
            pad,
        })
    }

    /// 消耗 @keyframes 规则。
    ///
    /// 格式：`@keyframes name { from { ... } 50% { ... } to { ... } }`
    pub(super) fn consume_keyframes_rule(&mut self) -> Option<KeyframesRule> {
        use crate::ast::*;

        self.skip_whitespace();

        // 读取动画名称（<keyframes-name> = <custom-ident> | <string>）——
        // custom-ident 排除 CSS-wide 关键字 + none（大小写不敏感）；string
        // 排除空串（"" 语料钉形）。此臂 None 时 body 未消费，走 dispatch
        // 共享 skip_malformed_qualified_rule 残余消耗（同非 Ident/String 臂）。
        // https://drafts.csswg.org/css-animations-1/#typedef-keyframes-name
        // https://drafts.csswg.org/css-values-4/#identifier-value
        let mut name_is_string = false;
        let name = match self.peek().clone() {
            Token::Ident(s) => {
                if matches!(
                    s.to_ascii_lowercase().as_str(),
                    "none" | "default" | "initial" | "inherit" | "unset" | "revert" | "revert-layer"
                ) {
                    return None;
                }
                self.advance();
                s
            }
            Token::String(s) => {
                if s.is_empty() {
                    return None;
                }
                self.advance();
                name_is_string = true;
                s
            }
            _ => return None,
        };

        self.skip_whitespace();

        // 期望 {
        if !matches!(self.peek(), Token::LBrace) {
            return None;
        }
        self.advance();

        // 解析关键帧块列表
        let mut keyframes = Vec::new();

        loop {
            self.skip_whitespace();
            if matches!(self.peek(), Token::RBrace | Token::Eof) {
                if matches!(self.peek(), Token::RBrace) {
                    self.advance();
                }
                break;
            }

            // https://drafts.csswg.org/css-animations-1/#typedef-keyframe-selector
            // 读取关键帧选择器（百分比、from、to），逗号分隔。
            let mut selectors = Vec::new();
            let mut selector_list_valid = true;
            loop {
                self.skip_whitespace();
                match self.peek().clone() {
                    Token::Ident(ref s) if s.eq_ignore_ascii_case("from") => {
                        selectors.push(KeyframeSelector::From);
                        self.advance();
                    }
                    Token::Ident(ref s) if s.eq_ignore_ascii_case("to") => {
                        selectors.push(KeyframeSelector::To);
                        self.advance();
                    }
                    Token::Percentage(pct) if pct.is_finite() && (0.0..=100.0).contains(&pct) => {
                        selectors.push(KeyframeSelector::Percentage(pct));
                        self.advance();
                    }
                    _ => {
                        // 无法识别的选择器，跳过这个关键帧块
                        selector_list_valid = false;
                        break;
                    }
                }

                self.skip_whitespace();
                if matches!(self.peek(), Token::Comma) {
                    self.advance();
                    self.skip_whitespace();
                    if matches!(self.peek(), Token::LBrace | Token::RBrace | Token::Eof) {
                        selector_list_valid = false;
                        break;
                    }
                } else {
                    break;
                }
            }

            if selectors.is_empty() || !selector_list_valid {
                self.skip_malformed_keyframe_block();
                continue;
            }

            self.skip_whitespace();

            // 期望 {
            if !matches!(self.peek(), Token::LBrace) {
                continue;
            }
            self.advance();

            // 解析声明块
            let declarations = self.consume_declaration_block();

            self.skip_whitespace();
            if matches!(self.peek(), Token::RBrace) {
                self.advance();
            }

            keyframes.push(KeyframeBlock {
                selectors,
                declarations,
            });
        }

        Some(KeyframesRule {
            name,
            name_is_string,
            keyframes,
        })
    }

    fn skip_malformed_keyframe_block(&mut self) {
        loop {
            match self.peek() {
                Token::LBrace => {
                    self.skip_simple_block();
                    return;
                }
                Token::RBrace | Token::Eof => return,
                _ => self.advance(),
            }
        }
    }

    /// 消耗 @layer 规则。
    ///
    /// 格式：`@layer <name> { <rules> }` 或 `@layer <name>;`
    ///
    /// k117（css-cascade-5 §cascading-utilities 层序）：收集模式下（pass-1）
    /// 登记层名进 [`Parser::layer_seq`]（声明序/首现序——rank = 位次），块体
    /// 形消费期间设 [`Parser::collect_layer`] 让层内 `@mixin` 收集携层 rank
    /// 参与裁决（强层胜、unlayered 最强——mixin-layers e3）；展开路径（pass-2）
    /// 注册表已裁决完，零额外工作。
    pub(super) fn consume_layer_rule(&mut self, mx: Mx) -> Option<LayerRule> {
        use crate::ast::*;

        self.skip_whitespace();

        // 读取层名称（可选）；statement 允许逗号分隔的层顺序声明。
        let first_name = match self.peek().clone() {
            Token::Ident(s) => {
                let n = s.clone();
                self.advance();
                n
            }
            Token::String(s) => {
                let n = s.clone();
                self.advance();
                n
            }
            // 匿名层：@layer { ... }
            Token::LBrace => String::new(),
            // @layer; — 声明-only（无名称无规则体）
            Token::Semicolon => {
                self.advance();
                return Some(LayerRule {
                    name: String::new(),
                    rules: vec![],
                });
            }
            _ => return None,
        };

        let mut names = vec![first_name];
        loop {
            self.skip_whitespace();
            if !matches!(self.peek(), Token::Comma) {
                break;
            }
            self.advance();
            self.skip_whitespace();
            match self.peek().clone() {
                Token::Ident(name) | Token::String(name) => {
                    names.push(name);
                    self.advance();
                }
                _ => return None,
            }
        }
        let name = names.join(",");

        // 期望 { 或 ;
        match self.peek() {
            Token::Semicolon => {
                // @layer <name>; — 仅声明层名。k117：声明序定级联层序（css-cascade-5
                // §cascading-utilities——层按首次声明序排序），逐名按序登记层序表
                //（首现 push；供 k117 collect pass 层内 @mixin rank 分配）。
                self.advance();
                for n in &names {
                    self.register_layer_name(n);
                }
                Some(LayerRule { name, rules: vec![] })
            }
            Token::LBrace => {
                if names.len() != 1 {
                    return None;
                }
                self.advance();

                // k117：层块内收集上下文——登记层名并取 rank（首次声明序），块体
                // 内 `@mixin` 收集携该 rank（collect_layer 暂切/恢复；匿名层不登记
                // 不追踪——保持 unlayered 与既有行为逐位同）。仅 k117 collect pass
                // 消费（collect_mixins = None 时 collect_mixin_* 早退，主 parse 零扰）。
                let rank = self.enter_layer_collect(&name);
                let saved_layer = self.collect_layer;
                self.collect_layer = rank;

                // 解析层内规则列表
                let rules = self.consume_rules_until_rbrace(mx);
                self.collect_layer = saved_layer;
                self.skip_whitespace();
                if matches!(self.peek(), Token::RBrace) {
                    self.advance();
                }

                Some(LayerRule { name, rules })
            }
            _ => None,
        }
    }

    /// k117：层名登记（层序表首现 push——声明序/块首现序定级联层序）。
    /// 匿名层（空名）不登记。
    pub(super) fn register_layer_name(&mut self, name: &str) {
        if name.is_empty() || self.layer_seq.iter().any(|n| n == name) {
            return;
        }
        self.layer_seq.push(name.to_string());
    }

    /// k117：层名登记并返回 rank（层序表位次＝级联强度，后声明层更强）。
    /// k128：匿名层（空名）按出现序占层序表真位（css-cascade-5 §layer——
    /// 每个匿名块独立成层入层序列表），兑现 k117 FIXME——driving:
    /// function-layer.html「Last anonymous layer wins」（匿名层同名竞争按
    /// 出现序裁决）。合成哨兵名 `\u{0}anon{表序}:{块序}`：`NUL` 前缀不可能
    /// 与 ident 撞；确定性命名使 pass-1/pass-2 同块同名判重命中（rank 一致）、
    /// `mixin_order` 分量跨表隔离。
    pub(super) fn enter_layer_collect(&mut self, name: &str) -> u32 {
        if name.is_empty() {
            self.anon_layer_seq += 1;
            let synth = format!("\u{0}anon{}:{}", self.mixin_order, self.anon_layer_seq);
            if !self.layer_seq.iter().any(|n| n == &synth) {
                self.layer_seq.push(synth.clone());
            }
            return self.layer_seq.iter().position(|n| n == &synth).unwrap_or_default() as u32;
        }
        self.register_layer_name(name);
        self.layer_seq.iter().position(|n| n == name).unwrap_or_default() as u32
    }

    /// 消耗 @import 规则。
    ///
    /// 格式：`@import url("path");` 或 `@import "path";`
    /// 可选媒体查询：`@import "style.css" screen and (max-width: 600px);`
    pub(super) fn consume_import_rule(&mut self) -> Option<ImportRule> {
        self.skip_whitespace();

        // 读取 URL：可以是 url(...) 或字符串字面量（css-values-5：带请求
        // 修饰符形取内层 url——@font-face src 描述符文法容修饰符，规则存活）
        let url = match self.peek().clone() {
            Token::Url(u) | Token::UrlWithModifiers(u, _) => {
                let result = u;
                self.advance();
                result
            }
            Token::String(s) => {
                let result = s;
                self.advance();
                result
            }
            _ => return None,
        };

        self.skip_whitespace();

        // 可选的媒体查询部分：收集直到分号。跟踪 `()`/`[]`/`{}`/Function 嵌套——
        // depth>0 时块内的 `;`/`,` 不作分隔/终止符（CSS Syntax「observing nesting」）；
        // `}` 在 depth==0 时是外层块（@media）结束，不消耗（让外层识别）——否则 `}` 被收进
        // media query 会吞掉外层闭合 + trailing 规则泄漏（driving: at-rule-013 #eob-complex
        // `@import "..." [; #eob-complex { background: red; } ] ...`）。
        let mut media_queries = Vec::new();
        let mut current_query = String::new();
        let mut group_depth: i32 = 0;

        loop {
            match self.peek() {
                Token::Semicolon if group_depth == 0 => {
                    self.advance();
                    break;
                }
                Token::RBrace if group_depth == 0 => {
                    // 外层块结束（@media 闭合）：不消耗 `}`，结束 @import（无 `;`）
                    break;
                }
                Token::Eof => {
                    break;
                }
                Token::Comma if group_depth == 0 => {
                    // 逗号分隔多个媒体查询
                    let trimmed = current_query.trim().to_string();
                    if !trimmed.is_empty() {
                        media_queries.push(trimmed);
                    }
                    current_query.clear();
                    self.advance();
                    self.skip_whitespace();
                }
                Token::Function(_) | Token::LParen | Token::LBracket | Token::LBrace => {
                    group_depth += 1;
                    current_query.push_str(&format!("{}", self.peek()));
                    self.advance();
                }
                Token::RParen | Token::RBracket | Token::RBrace => {
                    group_depth = (group_depth - 1).max(0);
                    current_query.push_str(&format!("{}", self.peek()));
                    self.advance();
                }
                Token::Whitespace => {
                    if !current_query.is_empty() && !current_query.ends_with(' ') {
                        current_query.push(' ');
                    }
                    self.advance();
                }
                _ => {
                    current_query.push_str(&format!("{}", self.peek()));
                    self.advance();
                }
            }
        }

        let trimmed = current_query.trim().to_string();
        if !trimmed.is_empty() {
            media_queries.push(trimmed);
        }

        Some(ImportRule { url, media_queries })
    }

    /// 消耗 @supports 规则。
    ///
    /// 格式：`@supports (<条件>) { <规则> }`
    pub(super) fn consume_supports_rule(&mut self, mx: Mx) -> Option<SupportsRule> {
        self.skip_whitespace();

        // 收集 prelude 文本（直到**括号外**的 `{`）。条件内可能含嵌套 `(`/`[`/`{` 或函数
        // `selector(...)`/`func(...)`（Function token 自带开括号），故须按括号深度区分条件
        // 内容与规则体起始。开括号类（LParen / Function / LBracket / 嵌套 LBrace）+1，
        // 闭括号类（RParen / RBracket / RBrace）-1，顶层 LBrace（depth==0）= 规则体起始。
        // driving: WPT css-supports-033/034 `not ({ ... })`；selector() regression。
        let mut prelude = String::new();
        let mut depth = 0i32;
        // R3880：多余右括号（如 `(margin: 0))`）会把 depth 压到负值（闭括号多于开括号），
        // 若守卫用 `== 0` 则后续顶层 `;`/`{` 全部失配 → prelude 吞掉其后所有合法规则
        //（at-supports-023/028/031 实证：畸形 @supports 后的绿规则整条消失）。守卫改
        // `<= 0`（闭括号超发后视为顶层）+ 闭括号钳零，双层免疫。
        loop {
            match self.peek() {
                Token::LBrace if depth <= 0 => break,
                // `@supports` 是块 at-rule（须有 `{...}`）。prelude 收集期间遇顶层 `;`
                //（depth==0，无块）= 畸形语句 → 返回 None（不消耗 `;`），由 consume_rule
                // 的 skip_malformed_qualified_rule 消耗 `;` 后继续下一条规则。否则 prelude
                // 会越过 `;` 吞掉紧跟其后的合法规则。driving: WPT at-supports-024 `@supports;`。
                Token::Semicolon if depth <= 0 => return None,
                Token::LParen | Token::Function(_) | Token::LBracket | Token::LBrace => {
                    depth += 1;
                    prelude.push_str(&format!("{}", self.peek()));
                    self.advance();
                }
                Token::RParen | Token::RBracket | Token::RBrace => {
                    depth = (depth - 1).max(0);
                    prelude.push_str(&format!("{}", self.peek()));
                    self.advance();
                }
                Token::Eof => return None,
                Token::Whitespace => {
                    prelude.push(' ');
                    self.advance();
                }
                _ => {
                    prelude.push_str(&format!("{}", self.peek()));
                    self.advance();
                }
            }
        }

        let condition = crate::supports_condition::parse_supports_condition(prelude.trim())?;

        self.skip_whitespace();

        // 期望 {
        if !matches!(self.peek(), Token::LBrace) {
            return None;
        }
        self.advance();

        // 解析规则列表
        let rules = self.consume_rules_until_rbrace(mx);
        self.skip_whitespace();
        if matches!(self.peek(), Token::RBrace) {
            self.advance();
        }

        Some(SupportsRule { condition, rules })
    }

    /// 消耗 @container 规则。
    ///
    /// 格式：`@container <name>? (<条件>) { <规则> }`
    pub(super) fn consume_container_rule(&mut self, mx: Mx) -> Option<ContainerRule> {
        let (name, condition, extra_conditions) = self.parse_container_prelude()?;

        self.skip_whitespace();

        // 期望 {
        if !matches!(self.peek(), Token::LBrace) {
            return None;
        }
        self.advance();

        // 解析规则列表
        let rules = self.consume_rules_until_rbrace(mx);
        self.skip_whitespace();
        if matches!(self.peek(), Token::RBrace) {
            self.advance();
        }

        Some(ContainerRule {
            name,
            condition,
            extra_conditions,
            rules,
        })
    }

    /// 解析 @container prelude：`<container-condition>#`（css-contain-3，停在 `{`
    /// 前）。顶层 `consume_container_rule` 与嵌套 @container（`build_parsed_at_rule`
    /// 的 prelude 重解析，R4582）共用。
    ///
    /// 段形式（`parse_container_segment`）：`<container-name>? <query>?`——query
    /// 缺席＝name-only 恒真形（`@container name {}`）；每段可带独立名（`(width),
    /// name (height)`，AST 只承载规则级单 name，段名读取后丢弃）。
    /// 条件形式：
    ///   (1) `(...)` 普通条件（collect 后走 string 级 parse_container_condition）；
    ///   (2) `size(...)` / `inline-size(...)` 函数形——tokenizer 把 `size(` 产成
    ///       `Function("size")`（ident 紧跟 `(`），Function token 已含 `(`；rebuild
    ///       交 parse_container_condition 路由 general-enclosed Unknown（k160）；
    ///   (3) `style(...)` / `not style(...)` / `not (...)`（css-conditional-5，
    ///       R4582；`not (...)` 括号形 k160）。
    /// R4126（css-conditional-5 §container-queries）：条件可逗号分隔多段 = OR
    ///（任一为真即应用）。旧实现只收第一段，逗号后遇非 `{` 整条规则丢弃
    ///（multiple-conditions-001 全败根因）。首段入 `condition`，后续段入
    /// `extra_conditions`（求值端 OR）。`or` 关键字复合与逗号形同语义（刀 ζ）；
    /// `and` 关键字折入当前段 And 链（绑定紧于 or，保序旋转）。k160。
    pub(super) fn parse_container_prelude(
        &mut self,
    ) -> Option<(Option<String>, ContainerCondition, Vec<ContainerCondition>)> {
        self.skip_whitespace();

        let parse_one_condition = |parser: &mut Self| -> Option<ContainerCondition> {
            parser.skip_whitespace();
            if matches!(parser.peek(), Token::LParen) {
                parser.advance(); // (
                let cond_text = parser.collect_paren_content()?;
                parse_container_condition(cond_text.trim())
            } else if let Token::Function(func) = parser.peek().clone() {
                if func.eq_ignore_ascii_case("style") {
                    parser.advance(); // Function token（已含 `(`）
                    let inner = parser.collect_paren_content()?;
                    return parse_style_condition(&inner);
                }
                if !func.eq_ignore_ascii_case("size") && !func.eq_ignore_ascii_case("inline-size") {
                    // k160：任意其他函数 token＝general-enclosed 函数形
                    //（css-conditional-5 `<general-enclosed>`）——合法保留、求值
                    // 恒 false；原拼写保形。此前 None → 整规则拒绝（`@container
                    // name foo(width)` unknown 组 rules.length 2→1 根因）。
                    parser.advance(); // Function token（已含 `(`）
                    let inner = parser.collect_paren_content()?;
                    return Some(ContainerCondition::Unknown(format!("{func}({inner})")));
                }
                let func = func.to_ascii_lowercase();
                parser.advance(); // Function token（已含 `(`）
                let inner = parser.collect_paren_content()?;
                parse_container_condition(&format!("{func}({inner})"))
            } else if let Token::Ident(word) = parser.peek().clone() {
                // `not style(...)` / `not (...)`：条件前缀否定（css-conditional-5）
                if !word.eq_ignore_ascii_case("not") {
                    return None;
                }
                parser.advance();
                parser.skip_whitespace();
                match parser.peek().clone() {
                    Token::Function(f) if f.eq_ignore_ascii_case("style") => {
                        parser.advance();
                        let inner = parser.collect_paren_content()?;
                        parse_style_condition(&inner).map(|mut c| {
                            if let ContainerCondition::Style { ref mut negated, .. } = c {
                                *negated = true;
                            }
                            c
                        })
                    }
                    // k160：`not (...)` 括号形——collect 后走 string 级递归（Not
                    // 包裹；内层 size/style/复合形由 parse_container_condition 承
                    // 载）。此前仅 style( 被接受——`not (width)`/`name not (width
                    // <= 500px)` 整 prelude None（at-container-parsing rule_valid
                    // not 形 got-1 根因）。
                    Token::LParen => {
                        parser.advance();
                        let inner = parser.collect_paren_content()?;
                        parse_container_condition(inner.trim()).map(|c| ContainerCondition::Not(Box::new(c)))
                    }
                    _ => None,
                }
            } else {
                None
            }
        };
        let parse_one_segment = |parser: &mut Self| -> Option<(Option<String>, ContainerCondition)> {
            parser.skip_whitespace();
            let seg_name = parser.read_container_name_candidate();
            if let Some(ref n) = seg_name {
                if container_name_reserved(n) {
                    return None;
                }
            }
            parser.skip_whitespace();
            match parser.peek() {
                // name-only 形＝恒真条件（css-contain-3 `<container-name>` 后无
                // query；段终 `{` 或逗号列表的 `,`——`@container container,
                // container2`）。无名空 prelude（`@container {}`）非法——name=None
                // 落 parse_one_condition 拒绝（test_cq_rule_invalid('')）。k160。
                Token::LBrace | Token::Comma if seg_name.is_some() => Some((seg_name, ContainerCondition::True)),
                _ => parse_one_condition(parser).map(|c| (seg_name, c)),
            }
        };

        let (name, mut condition) = parse_one_segment(self)?;

        let mut extra_conditions: Vec<ContainerCondition> = Vec::new();
        loop {
            self.skip_whitespace();
            let is_or = matches!(self.peek(), Token::Comma)
                || matches!(self.peek(), Token::Ident(w) if w.eq_ignore_ascii_case("or"));
            let is_and = matches!(self.peek(), Token::Ident(w) if w.eq_ignore_ascii_case("and"));
            if is_or {
                // 逗号/or＝规则级 OR（任一段为真即应用；刀 ζ or-复合形）——段条件
                // 轮转入 extra_conditions 保序（condition 恒持最末段，收尾旋转回首，
                // 求值端 OR 语义零改动）。随机函数形条件 garbage-parse 为 String
                // 保形 Size 条件 → 求值恒 false ＝ unknown。k160 修订：非首段段名
                // 由 Named 变体承载（css-conditional-5：每段可带独立名，`(width),
                // name (height)`/`--foo ,--bar`——此前段名读取后丢弃，求值端
                // nearest-custom 通道错配 + conditionText 回卷丢名，driving:
                // comma-separated-invalidation 初始态/at-container-serialization
                // multi-name 键）。
                self.advance();
                let (seg_name, seg) = parse_one_segment(self)?;
                let seg = match seg_name {
                    Some(n) => ContainerCondition::Named(n, Box::new(seg)),
                    None => seg,
                };
                extra_conditions.push(std::mem::replace(&mut condition, seg));
            } else if is_and {
                // `and` 关键字复合（css-contain-3：and 绑定紧于 or——折入当前段
                // And 链，逗号/or 段界不受扰；`(a) or (b) and (c)` ＝ a or (b and c)）。
                // k160：此前 token 级无 and 臂——`(a) and (b)` 段后遇 Ident 断
                // loop、期望 `{` 落空整规则丢弃（at-container-parsing and 复合
                // got-1 根因）。右段段名同 Named 承载。
                self.advance();
                let (seg_name, right) = parse_one_segment(self)?;
                let right = match seg_name {
                    Some(n) => ContainerCondition::Named(n, Box::new(right)),
                    None => right,
                };
                condition = ContainerCondition::And(Box::new(condition), Box::new(right));
            } else {
                break;
            }
        }
        if !extra_conditions.is_empty() {
            extra_conditions.push(condition);
            condition = extra_conditions.remove(0);
        }

        Some((name, condition, extra_conditions))
    }

    /// 读取可选容器名候选（k160 自 parse_container_prelude 抽出）：ident 后随
    /// 条件起始（`(` / `not` / 任意函数 token）或段终（`{` / `,`）时为名，否则
    /// 回退位置（`screen` 等媒体型 ident 非名）。`not`/`and`/`or`（ASCII ci）
    /// 永不作为名——语法关键字（`(not (X))` 的 not 若被吃成名，保留字校验会
    /// 整段拒绝；`@container not (width)` rule_valid 形同理）。
    fn read_container_name_candidate(&mut self) -> Option<String> {
        if let Token::Ident(s) = self.peek().clone() {
            if s.eq_ignore_ascii_case("not") || s.eq_ignore_ascii_case("and") || s.eq_ignore_ascii_case("or") {
                return None;
            }
            let pos_before = self.pos;
            self.advance();
            self.skip_whitespace();
            let next_ok = match self.peek() {
                Token::LParen => true,
                Token::Ident(n) => n.eq_ignore_ascii_case("not"),
                // 任意函数 token＝potential general-enclosed 条件起始
                //（css-conditional-5 `<general-enclosed>` 函数形，`foo(width)`）
                Token::Function(_) => true,
                Token::LBrace | Token::Comma => true,
                _ => false,
            };
            if next_ok {
                return Some(s);
            }
            // 后面不是条件起始/段终 → 回退，这不是名称
            self.pos = pos_before;
        }
        None
    }

    /// 收集已消耗 `(` 后的括号内容文本，直到匹配 `)`（嵌套 `()` 保留）。
    /// 供 `consume_container_rule` 条件收集复用。EOF（未闭合）返回 None。
    pub(super) fn collect_paren_content(&mut self) -> Option<String> {
        let mut text = String::new();
        let mut depth = 1;
        loop {
            match self.peek() {
                Token::LParen => {
                    depth += 1;
                    text.push('(');
                    self.advance();
                }
                // Function token（如 `size(`）已隐含一个 `(`——其匹配 `)` 须纳入深度计数，
                // 否则 `(size(min-width: 400px))` 的内层 `)`（size 闭合）会把 depth 提前归零，
                // 仅收集到 `size(min-width: 400px`（无闭合），致 parse_container_condition 失败
                //（driving: test_container_with_size_function `(size(...))` 形式）。
                Token::Function(_) => {
                    depth += 1;
                    text.push_str(&format!("{}", self.peek()));
                    self.advance();
                }
                Token::RParen => {
                    depth -= 1;
                    if depth == 0 {
                        self.advance(); // )
                        break;
                    }
                    text.push(')');
                    self.advance();
                }
                Token::Whitespace => {
                    text.push(' ');
                    self.advance();
                }
                Token::Eof => return None,
                _ => {
                    text.push_str(&format!("{}", self.peek()));
                    self.advance();
                }
            }
        }
        Some(text)
    }
    /// 消耗 `@function` 规则（css-mixins-1 §2.1）。driving: wptfyi-css k109
    /// custom-function 8 键。
    ///
    /// 格式：`@function --name(--a <length>, --b: 10px) returns <length> { decls }`
    /// prelude = `<function-token>`（双杠名，tokenizer 消费 `--foo(` 为 Function
    /// token）＋可选参数列表＋可选 `returns <css-type>`；body = 声明块（locals
    /// custom properties ＋ `result` 描述符；§2.1.2 unknown descriptors
    /// invalid-ignored 不废规则；conditional group rules 块本轮 unsupported，
    /// 解析层按畸形声明跳过 FIXME——测试页 body 零 @media 驱动）。prelude 非法
    ///（非双杠 Function token / 体缺失）→ None 走链尾
    /// skip_malformed_qualified_rule 消耗整条 extent（@property 臂同型）。
    /// <https://drafts.csswg.org/css-mixins-1/#function-rule>
    pub(super) fn consume_function_rule(&mut self) -> Option<FunctionRule> {
        self.skip_whitespace();
        // §2.1.1：<function-token> 名须双杠起，否则定义 invalid。
        let fname = match self.peek().clone() {
            Token::Function(s) if s.starts_with("--") => {
                self.advance();
                s
            }
            _ => {
                self.skip_malformed_qualified_rule();
                return None;
            }
        };
        let _ = &fname;

        // 参数列表 token 级文法解析（wptfyi-css k114：`<function-parameter-list>`
        // 严格门——空段拒/尾逗号容忍/类型分量白名单/default 类型核验，机制见
        // [`Parser::parse_function_param_list`]）。文法非法 → None 走链尾恢复
        //（与 name 门同型）。
        let Some(params) = self.parse_function_param_list() else {
            self.skip_malformed_qualified_rule();
            return None;
        };
        // §2.1.1：参数重名 → 规则 invalid。
        for (i, p) in params.iter().enumerate() {
            if params[..i].iter().any(|q| q.name == p.name) {
                return None;
            }
        }

        // 可选 `returns <css-type>`（§2.1.1；缺省 type(*)）。类型 token 收集到
        // 规则体 `{` 并过文法门（单分量 `<known>`/裸 ident/type() 复合形；裸
        // 联合/裸 `*`/`<transform-list>` 乘数 invalid——wptfyi-css k114）。
        let mut returns: Option<String> = None;
        self.skip_whitespace();
        if let Token::Ident(s) = self.peek().clone() {
            if s.eq_ignore_ascii_case("returns") {
                self.advance();
                let mut ty_tokens: Vec<Token> = Vec::new();
                loop {
                    match self.peek() {
                        Token::LBrace | Token::Eof => break,
                        Token::Semicolon => {
                            // 语句形畸形：`@function --f() returns <n>;`——extent
                            // 到 `;` 已尽，走 None 上层恢复。
                            self.skip_malformed_qualified_rule();
                            return None;
                        }
                        _ => ty_tokens.push(self.peek().clone()),
                    }
                    self.advance();
                }
                // 文法门：空类型（`returns;`/`returns {`）与分量残留（`returns *`、
                // `returns auto | none`、`returns <length>!`）→ invalid。
                let trimmed = trim_ws_tokens(&ty_tokens);
                if trimmed.is_empty() || parse_bare_type_spec(trimmed).is_none() {
                    return None;
                }
                returns = Some(tokens_text_cssom(trimmed));
            }
        }

        self.skip_whitespace();
        if !matches!(self.peek(), Token::LBrace) {
            // 非 `{`（语句形式）：返回 None，上层消费残余。
            self.skip_malformed_qualified_rule();
            return None;
        }
        self.advance(); // {

        let body = self.consume_function_body_items();

        self.skip_whitespace();
        if matches!(self.peek(), Token::RBrace) {
            self.advance();
        }

        Some(FunctionRule {
            name: fname,
            params,
            returns,
            body,
            // k128：携当前级联层 rank（collect 端同名裁决——§2.1.1 stronger
            // cascade layer wins；k117 @mixin 同源 `collect_layer`）。
            layer: self.collect_layer,
        })
    }

    /// `@function` 体条目解析（css-mixins-1 §conditional-rules，k124）：平面
    /// 声明（locals `--` 名＋`result` 描述符）与条件规则组（@supports/@media/
    /// @container 外壳——组体按体条目递归）源序交错；其余块形 @ 规则整块跳过
    ///（unknown descriptor 同式 invalid-ignored 不废规则，§2.1.2）。
    /// <https://drafts.csswg.org/css-mixins-1/#conditional-rules>
    fn consume_function_body_items(&mut self) -> Vec<FunctionBodyItem> {
        let mut items = Vec::new();
        loop {
            self.skip_whitespace();
            match self.peek() {
                Token::RBrace | Token::Eof => break,
                Token::Semicolon => {
                    self.advance();
                }
                Token::AtKeyword(name) => match name.to_ascii_lowercase().as_str() {
                    "supports" | "media" | "container" => {
                        let lower = name.to_ascii_lowercase();
                        if let Some(group) = self.consume_function_conditional_group(&lower) {
                            items.push(FunctionBodyItem::Conditional(group));
                        } else {
                            // prelude 文法非法或无块体：组整块跳过（规则 invalid
                            // 不废函数——与 unknown descriptor 同式）。
                            self.skip_function_conditional_extent();
                        }
                    }
                    _ => self.skip_function_conditional_extent(),
                },
                _ => match self.consume_declaration() {
                    Some(decl) => {
                        // locals（`--` 名——consume_declaration 对 `--` 保留原
                        // 文大小写）＋ `result` 描述符（ASCII 小写归一）；常规
                        // 属性描述符丢弃（invalid-ignored）。
                        if decl.property.starts_with("--") || decl.property == "result" {
                            items.push(FunctionBodyItem::Decl(FunctionDecl {
                                name: decl.property,
                                value: decl.value,
                            }));
                        }
                        if matches!(self.peek(), Token::Semicolon) {
                            self.advance();
                        }
                    }
                    None => self.skip_malformed_declaration(),
                },
            }
        }
        items
    }

    /// 条件规则组解析（k124）：prelude 文法解析复用各条件语法入口（@supports
    /// → [`crate::supports_condition::parse_supports_condition`]；@media →
    /// [`crate::media_query::parse_media_query`] 逗号列表＝OR；@container →
    /// [`Parser::parse_container_prelude`]），组体按体条目递归。解析失败返回
    /// None（调用方整块跳过，不废外层函数）。
    fn consume_function_conditional_group(&mut self, kind: &str) -> Option<FunctionConditionalGroup> {
        // 调用方在 AtKeyword 臂内进入（token 未消耗）——此处消耗之
        //（consume_rule 顶层分派对 @supports 同式先剥再收 prelude）。
        self.advance();
        self.skip_whitespace();
        let cond_kind = match kind {
            "supports" => {
                let prelude = self.collect_function_cond_prelude();
                FunctionCondKind::Supports(crate::supports_condition::parse_supports_condition(prelude.trim())?)
            }
            "media" => {
                let prelude = self.collect_function_cond_prelude();
                FunctionCondKind::Media(crate::media_query::parse_media_query(prelude.trim())?)
            }
            // 体级 @container 判据：无名条件＝最近容器（css-contain-3）。具名
            // 与逗号多条件 OR 域 FIXME（判据页未涉）。
            "container" => {
                let (name, condition, extra) = self.parse_container_prelude()?;
                let _ = (name, extra);
                FunctionCondKind::Container(condition)
            }
            _ => return None,
        };
        self.skip_whitespace();
        if !matches!(self.peek(), Token::LBrace) {
            return None;
        }
        self.advance();
        let children = self.consume_function_body_items();
        self.skip_whitespace();
        if matches!(self.peek(), Token::RBrace) {
            self.advance();
        }
        Some(FunctionConditionalGroup {
            kind: cond_kind,
            children,
        })
    }

    /// 条件 prelude 收集（k124）：深度感知扫到顶层 `{`/`;`/`}`/EOF（闭括号钳
    /// 零双层免疫——R3880 同式，畸形条件不吞外层体）。不消耗终止 token。
    fn collect_function_cond_prelude(&mut self) -> String {
        let mut prelude = String::new();
        let mut depth = 0i32;
        loop {
            match self.peek() {
                Token::Eof | Token::LBrace | Token::Semicolon | Token::RBrace if depth <= 0 => break,
                Token::LParen | Token::Function(_) | Token::LBracket | Token::LBrace => {
                    depth += 1;
                    prelude.push_str(&format!("{}", self.peek()));
                    self.advance();
                }
                Token::RParen | Token::RBracket | Token::RBrace => {
                    depth = (depth - 1).max(0);
                    prelude.push_str(&format!("{}", self.peek()));
                    self.advance();
                }
                Token::Whitespace => {
                    prelude.push(' ');
                    self.advance();
                }
                _ => {
                    prelude.push_str(&format!("{}", self.peek()));
                    self.advance();
                }
            }
        }
        prelude
    }

    /// 体级 @ 规则整跳（k124）：prelude 深度感知扫到顶层 `{`（块体 [`Parser::
    /// skip_simple_block`] 整跳）或 `;`（语句形消耗）/`}`/EOF（留调用方）。
    fn skip_function_conditional_extent(&mut self) {
        let mut depth = 0i32;
        loop {
            match self.peek() {
                Token::Eof => return,
                Token::LBrace if depth <= 0 => break,
                Token::Semicolon if depth <= 0 => {
                    self.advance();
                    return;
                }
                Token::RBrace if depth <= 0 => return,
                Token::LParen | Token::Function(_) | Token::LBracket | Token::LBrace => {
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
        if matches!(self.peek(), Token::LBrace) {
            self.skip_simple_block();
        }
    }
}

fn starts_with_oblique_token(value: &str) -> bool {
    let Some(rest) = value.strip_prefix("oblique") else {
        return false;
    };
    rest.is_empty() || rest.starts_with(char::is_whitespace) || rest.starts_with('(')
}

/// 容器名保留字（css-contain-3 `<container-name>` 排除：CSS-wide 关键字
/// inherit/initial/unset/revert/revert-layer/revert-rule + default + none +
/// 组合词 and/or/not——ASCII case-insensitive；k160，driving: at-container-
/// parsing 名验证组 INITIAL/Unset/deFAULT/None/And/oR/nOt 各形——此前名仅作
/// 求值键不过滤，not 括号臂修复后保留字须显式拒绝防翻红）。
fn container_name_reserved(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        "inherit"
            | "initial"
            | "unset"
            | "revert"
            | "revert-layer"
            | "revert-rule"
            | "default"
            | "none"
            | "and"
            | "or"
            | "not"
    )
}

/// 顶层逗号切分（css-parser 单源，求值侧实参切分复用）：`()` 函数/嵌套
///（Function token 隐含 `(`）与 `{}` 花括号块深度感知；字符串字面内逗号
/// 不识别。返回非空段切片。
pub fn split_top_level_commas(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut start = 0usize;
    for (i, ch) in text.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => depth -= 1,
            '{' => depth += 1,
            '}' => depth -= 1,
            ',' if depth == 0 => {
                out.push(&text[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    let tail = &text[start..];
    if !tail.trim().is_empty() || !out.is_empty() {
        out.push(tail);
    }
    out
}

/// 顶层分号切分（css-values-5 §if-notation 声明切面单源）：声明列表/
/// if() 子句的 `;` 分隔——`()` 函数嵌套（if()/style() 内分号非终止符）
/// 与 `[]{}` 深度感知＋字符串字面（`"a;b"` 内分号不识别，`\` 转义跳越）
/// ＋注释（`/* a;b */` 内分号不识别——R4441 vlr-017 实证，注释内 `;`
/// 误切产生假声明边界）。
/// 杂散闭括号钳零不吞后随段。空尾段丢弃（空段内保留，调用方 trim 跳越）。
/// inline style 属性解析（style-system parse_inline_style）与 js_dom_bridge
/// merge/remove 写面同源复用——裸 split(';') 曾在 `if(style(--x: 3): v;
/// else: w)` 处截断（k111 刀实证）。
/// <https://drafts.csswg.org/css-values-5/#if-notation>
pub fn split_top_level_semicolons(text: &str) -> Vec<&str> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut start = 0usize;
    let mut i = 0usize;
    while i < bytes.len() {
        match bytes[i] {
            b'"' | b'\'' => {
                let q = bytes[i];
                let mut j = i + 1;
                while j < bytes.len() {
                    if bytes[j] == b'\\' {
                        j += 2;
                        continue;
                    }
                    if bytes[j] == q {
                        break;
                    }
                    j += 1;
                }
                i = j + 1;
                continue;
            }
            b'/' if i + 1 < bytes.len() && bytes[i + 1] == b'*' => {
                // 注释整段跳越（分号不识别）；未闭合 `/*` 吞其后剩余。
                i = match text[i..].find("*/") {
                    Some(rel) => i + rel + 2,
                    None => bytes.len(),
                };
                continue;
            }
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth = (depth - 1).max(0),
            b';' if depth == 0 => {
                out.push(&text[start..i]);
                start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    let tail = &text[start..];
    if !tail.trim().is_empty() {
        out.push(tail);
    }
    out
}

/// 剥除 CSS 注释 `/* ... */`（声明切面词法预处理——tokenizer 快路径绕过
/// consume_comment 时注释滞留字符串：inline style 属性、DOM style 写面。
/// R4441 vlr-017 实证 `margin-left: 4em; /* c */ overflow: hidden` 行内注释
/// 使 `/* c */ overflow` 属性名污染查表丢弃，整声明失效）。语义对齐
/// CSS Syntax §comments 与 §url-token：
/// - 注释以**单空格替换**（注释是词法分隔符，`120/*c*/75%` 不得拼成 `12075%`）；
/// - 未闭合 `/*` 吞其后剩余（consume_comment EOF 语义）；
/// - 字符串字面 `"..."`/`'...'` 内 `/*` 非注释（`\` 转义跳越；未闭合字符串
///   吞其后剩余原样保留——bad-string 语义）；
/// - 未加引号 `url(...)` 内 `/*` 是合法 url code point 非注释——`url(a/*b)`
///   原样（`url(` 前贴 ident 字符时不视为 url 函数；url 态内字符串感知，
///   未闭合吞尾原样）。
///
/// <https://drafts.csswg.org/css-syntax-3/#comments>
pub fn strip_css_comments(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'*' {
            out.push(' ');
            i = match text[i..].find("*/") {
                Some(rel) => i + rel + 2,
                None => bytes.len(),
            };
            continue;
        }
        if bytes[i] == b'"' || bytes[i] == b'\'' {
            let q = bytes[i];
            let start = i;
            let mut j = i + 1;
            loop {
                if j >= bytes.len() {
                    // 未闭合字符串吞尾原样（内含 `/*` 不剥）。
                    j = bytes.len();
                    break;
                }
                if bytes[j] == b'\\' {
                    j += 2;
                    // 对齐字符边界（转义目标可能是多字节字符）。
                    while j < bytes.len() && (bytes[j] & 0xC0) == 0x80 {
                        j += 1;
                    }
                    continue;
                }
                if bytes[j] == q {
                    j += 1;
                    break;
                }
                j += 1;
            }
            out.push_str(&text[start..j.min(bytes.len())]);
            i = j;
            continue;
        }
        if (bytes[i] == b'u' || bytes[i] == b'U')
            && i + 4 <= bytes.len()
            && (bytes[i + 1] | 0x20) == b'r'
            && (bytes[i + 2] | 0x20) == b'l'
            && bytes[i + 3] == b'('
            && !ident_byte(i.checked_sub(1).map(|p| bytes[p]))
        {
            // 未加引号 url(：扫到首个字符串外 `)`，内含 `/*` 原样。
            let start = i;
            let mut j = i + 4;
            while j < bytes.len() {
                if bytes[j] == b'"' || bytes[j] == b'\'' {
                    let q = bytes[j];
                    j += 1;
                    while j < bytes.len() && bytes[j] != q {
                        if bytes[j] == b'\\' {
                            j += 1;
                        }
                        j += 1;
                    }
                    j += 1;
                    continue;
                }
                if bytes[j] == b')' {
                    break;
                }
                j += 1;
            }
            let end = j.min(bytes.len());
            out.push_str(&text[start..end]);
            i = end;
            continue;
        }
        let c = text[i..].chars().next().expect("字节索引处必有字符");
        out.push(c);
        i += c.len_utf8();
    }
    out
}

/// ident 组成字节（ident 边界判定——`curl(` 的 `url(` 前缀不视为 url 函数）。
/// ASCII 字母/数字/`-`/`_` 及非 ASCII（保守：非 ASCII 前缀按 ident 一部分）。
fn ident_byte(b: Option<u8>) -> bool {
    match b {
        Some(c) => c >= 0x80 || c == b'-' || c == b'_' || c.is_ascii_alphanumeric(),
        None => false,
    }
}

#[cfg(test)]
mod split_top_level_semicolons_tests {
    use super::split_top_level_semicolons;

    #[test]
    fn nested_semicolon_not_split() {
        // if() 子句分隔 `;` 在嵌套括号内——不切。
        assert_eq!(
            split_top_level_semicolons("if(style(--x: 3): v; else: w)"),
            vec!["if(style(--x: 3): v; else: w)"]
        );
    }

    #[test]
    fn top_level_semicolon_splits_and_drops_empty_tail() {
        assert_eq!(split_top_level_semicolons("a: 1; b: 2;"), vec!["a: 1", " b: 2"]);
        assert_eq!(split_top_level_semicolons("a: 1; ; b: 2"), vec!["a: 1", " ", " b: 2"]);
    }

    #[test]
    fn string_literal_semicolon_not_split() {
        assert_eq!(
            split_top_level_semicolons("content: \"a;b\"; color: red"),
            vec!["content: \"a;b\"", " color: red"]
        );
        // 转义引号内分号不切；杂散闭括号钳零不吞后随段。
        assert_eq!(
            split_top_level_semicolons("content: \"a\\\";b\"; ) ; color: red"),
            vec!["content: \"a\\\";b\"", " ) ", " color: red"]
        );
    }

    #[test]
    fn comment_semicolon_not_split() {
        // R4441：注释内分号非声明边界；未闭合注释吞尾。
        assert_eq!(
            split_top_level_semicolons("color: red /* a;b */; width: 1px"),
            vec!["color: red /* a;b */", " width: 1px"]
        );
        assert_eq!(
            split_top_level_semicolons("color: red /* 未闭合 ;"),
            vec!["color: red /* 未闭合 ;"]
        );
        // 字符串内 `/*` 不是注释起点（字符串臂优先）。
        assert_eq!(
            split_top_level_semicolons("content: \"/*a;b*/\"; color: red"),
            vec!["content: \"/*a;b*/\"", " color: red"]
        );
    }
}

#[cfg(test)]
mod strip_css_comments_tests {
    use super::strip_css_comments;

    #[test]
    fn comment_replaced_by_single_space() {
        // 注释是词法分隔符：空格替换（`120/*c*/75%` 不得拼成 `12075%`）。
        assert_eq!(strip_css_comments("120/* c */75%"), "120 75%");
        assert_eq!(strip_css_comments("/* c */ width: 100px"), "  width: 100px");
    }

    #[test]
    fn unclosed_comment_swallows_rest() {
        // 未闭合注释替换单空格＋原文注释前空格保留（双空格）。
        assert_eq!(strip_css_comments("width /* c"), "width  ");
        assert_eq!(strip_css_comments("a /* x */ b"), "a   b");
    }

    #[test]
    fn string_literal_comment_kept() {
        assert_eq!(
            strip_css_comments("content: \"/* not c */\""),
            "content: \"/* not c */\""
        );
        assert_eq!(strip_css_comments("content: '/*'"), "content: '/*'");
        // 转义引号：\" 后注释照剥；未闭合字符串吞尾原样。
        assert_eq!(strip_css_comments("x: \"a\\\"/*\" ; y /* c */"), "x: \"a\\\"/*\" ; y  ");
        assert_eq!(strip_css_comments("x: \"unclosed /* keep"), "x: \"unclosed /* keep");
    }

    #[test]
    fn unquoted_url_comment_kept() {
        assert_eq!(strip_css_comments("url(a/*b)"), "url(a/*b)");
        assert_eq!(
            strip_css_comments("background: url(a/*b) /* c */"),
            "background: url(a/*b)  "
        );
        // 带引号 url 由字符串态覆盖；url 态内字符串感知（`)` 在字符串内不终止）。
        assert_eq!(strip_css_comments("url(\"a/*b\")"), "url(\"a/*b\")");
        assert_eq!(strip_css_comments("url(\"a)b\"/*c*/)"), "url(\"a)b\"/*c*/)");
        // 前贴 ident 字符（curl(）不视为 url 函数——注释照剥。
        assert_eq!(strip_css_comments("curl(a/*b*/c)"), "curl(a c)");
    }

    #[test]
    fn multibyte_comment_removal_no_panic() {
        // 多字节字符与注释混排（边界对齐）。
        assert_eq!(strip_css_comments("色/* c */值"), "色 值");
        assert_eq!(strip_css_comments("x: \"日\\\"月\"/* c */"), "x: \"日\\\"月\" ");
    }
}
