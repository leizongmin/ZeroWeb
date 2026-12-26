//! CSS Inline Layout 3 `text-box-trim` / `text-box-edge` / `text-box` 简写解析与序列化。
//!
//! https://drafts.csswg.org/css-inline-3/#text-box-trim
//! https://drafts.csswg.org/css-inline-3/#text-box-edge
//! https://drafts.csswg.org/css-inline-3/#propdef-text-box

/// `text-box-trim` 计算值（非继承，初始 `none`）。
///
/// https://drafts.csswg.org/css-inline-3/#text-box-trim
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub enum TextBoxTrimValue {
    /// 不裁剪（初始值）。
    #[default]
    None,
    /// 裁剪块起始侧（首行）。
    TrimStart,
    /// 裁剪块结束侧（末行）。
    TrimEnd,
    /// 同时裁剪块起始侧与块结束侧。
    TrimBoth,
}

impl TextBoxTrimValue {
    /// 解析 `text-box-trim` 属性值。
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "none" => Some(Self::None),
            "trim-start" => Some(Self::TrimStart),
            "trim-end" => Some(Self::TrimEnd),
            "trim-both" => Some(Self::TrimBoth),
            _ => None,
        }
    }

    /// 序列化为规范 CSS 关键字。
    pub fn as_css_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::TrimStart => "trim-start",
            Self::TrimEnd => "trim-end",
            Self::TrimBoth => "trim-both",
        }
    }

    /// 是否裁剪块起始侧。
    #[inline]
    pub fn trims_start(self) -> bool {
        matches!(self, Self::TrimStart | Self::TrimBoth)
    }

    /// 是否裁剪块结束侧。
    #[inline]
    pub fn trims_end(self) -> bool {
        matches!(self, Self::TrimEnd | Self::TrimBoth)
    }
}

/// `text-box-edge` over（块起始 / 文本上缘）边。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextEdgeOver {
    /// `text`（字体 ascent）。
    Text,
    /// `cap`（大写字母高度 cap-height）。
    Cap,
    /// `ex`（小写字母高度 x-height）。
    Ex,
    /// `ideographic`（表意文字 over 边）。
    Ideographic,
    /// `ideographic-ink`（表意文字墨迹 over 边）。
    IdeographicInk,
}

impl TextEdgeOver {
    fn parse(tok: &str) -> Option<Self> {
        match tok {
            "text" => Some(Self::Text),
            "cap" => Some(Self::Cap),
            "ex" => Some(Self::Ex),
            "ideographic" => Some(Self::Ideographic),
            "ideographic-ink" => Some(Self::IdeographicInk),
            _ => None,
        }
    }

    fn as_css_str(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Cap => "cap",
            Self::Ex => "ex",
            Self::Ideographic => "ideographic",
            Self::IdeographicInk => "ideographic-ink",
        }
    }
}

/// `text-box-edge` under（块结束 / 文本下缘）边。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextEdgeUnder {
    /// `text`（字体 descent）。
    Text,
    /// `alphabetic`（字母基线）。
    Alphabetic,
    /// `ideographic`（表意文字 under 边）。
    Ideographic,
    /// `ideographic-ink`（表意文字墨迹 under 边）。
    IdeographicInk,
}

impl TextEdgeUnder {
    fn parse(tok: &str) -> Option<Self> {
        match tok {
            "text" => Some(Self::Text),
            "alphabetic" => Some(Self::Alphabetic),
            "ideographic" => Some(Self::Ideographic),
            "ideographic-ink" => Some(Self::IdeographicInk),
            _ => None,
        }
    }

    fn as_css_str(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Alphabetic => "alphabetic",
            Self::Ideographic => "ideographic",
            Self::IdeographicInk => "ideographic-ink",
        }
    }
}

/// `text-box-edge` 计算值（继承，初始 `auto`）。
///
/// https://drafts.csswg.org/css-inline-3/#text-box-edge
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TextBoxEdgeValue {
    /// `auto`（等效于 `text text`）。
    #[default]
    Auto,
    /// 显式指定的 `(over, under)` 边对。
    Edges {
        /// over 边（块起始）。
        over: TextEdgeOver,
        /// under 边（块结束）。
        under: TextEdgeUnder,
    },
}

// rustc 1.99 移除浮点 Hash（NaN ≠ NaN / -0.0 == 0.0 违反契约）——Debug 串哈希：
// 确定性（shortest-roundtrip 跨运行稳定）含变体名与载荷文本；NaN 载荷并桶仅
// 影响 memo 命中率（非法 CSS 值），不产正确性问题。
impl std::hash::Hash for TextBoxEdgeValue {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        std::hash::Hash::hash(&format!("{self:?}"), state);
    }
}

impl TextBoxEdgeValue {
    /// 解析 `text-box-edge` 属性值（CSS Inline 3 §4.2）。
    pub fn parse(value: &str) -> Option<Self> {
        let lower = value.trim().to_ascii_lowercase();
        let toks: Vec<&str> = lower.split_ascii_whitespace().collect();
        match toks.as_slice() {
            ["auto"] => Some(Self::Auto),
            [single] => match *single {
                "text" => Some(Self::Edges {
                    over: TextEdgeOver::Text,
                    under: TextEdgeUnder::Text,
                }),
                "ideographic" => Some(Self::Edges {
                    over: TextEdgeOver::Ideographic,
                    under: TextEdgeUnder::Ideographic,
                }),
                "ideographic-ink" => Some(Self::Edges {
                    over: TextEdgeOver::IdeographicInk,
                    under: TextEdgeUnder::IdeographicInk,
                }),
                "cap" => Some(Self::Edges {
                    over: TextEdgeOver::Cap,
                    under: TextEdgeUnder::Text,
                }),
                "ex" => Some(Self::Edges {
                    over: TextEdgeOver::Ex,
                    under: TextEdgeUnder::Text,
                }),
                "alphabetic" => Some(Self::Edges {
                    over: TextEdgeOver::Text,
                    under: TextEdgeUnder::Alphabetic,
                }),
                _ => None,
            },
            [a, b] => Some(Self::Edges {
                over: TextEdgeOver::parse(a)?,
                under: TextEdgeUnder::parse(b)?,
            }),
            _ => None,
        }
    }

    /// 序列化为 CSS Inline 3 最短规范形式。
    pub fn to_css_string(self) -> String {
        match self {
            Self::Auto => "auto".to_string(),
            Self::Edges { over, under } => match (over, under) {
                (TextEdgeOver::Text, TextEdgeUnder::Text) => "text".to_string(),
                (TextEdgeOver::Ideographic, TextEdgeUnder::Ideographic) => "ideographic".to_string(),
                (TextEdgeOver::IdeographicInk, TextEdgeUnder::IdeographicInk) => "ideographic-ink".to_string(),
                (TextEdgeOver::Cap, TextEdgeUnder::Text) => "cap".to_string(),
                (TextEdgeOver::Ex, TextEdgeUnder::Text) => "ex".to_string(),
                (TextEdgeOver::Text, TextEdgeUnder::Alphabetic) => "alphabetic".to_string(),
                _ => format!("{} {}", over.as_css_str(), under.as_css_str()),
            },
        }
    }

    /// 有效 `(over, under)` 边（`auto` 回落为 `(Text, Text)`）。
    #[inline]
    pub fn effective_edges(self) -> (TextEdgeOver, TextEdgeUnder) {
        match self {
            Self::Auto => (TextEdgeOver::Text, TextEdgeUnder::Text),
            Self::Edges { over, under } => (over, under),
        }
    }
}

/// 解析 `text-box` 简写（CSS Inline 3 §4.3: `normal | <'text-box-trim'> || <'text-box-edge'>`）。
///
/// 省略 `text-box-trim` 时默认 `trim-both`；省略 `text-box-edge` 时默认 `auto`。
///
/// https://drafts.csswg.org/css-inline-3/#propdef-text-box
pub fn parse_text_box_shorthand(value: &str) -> Option<(TextBoxTrimValue, TextBoxEdgeValue)> {
    let lower = value.trim().to_ascii_lowercase();
    let toks: Vec<&str> = lower.split_ascii_whitespace().collect();
    if toks.is_empty() {
        return None;
    }
    if toks == ["normal"] {
        return Some((TextBoxTrimValue::None, TextBoxEdgeValue::Auto));
    }

    let mut trim: Option<TextBoxTrimValue> = None;
    let mut edge_toks: Vec<&str> = Vec::new();
    let mut seen_edge = false;
    for &tok in &toks {
        if let Some(t) = TextBoxTrimValue::parse(tok) {
            if trim.is_some() {
                return None;
            }
            // 不允许 trim 夹在两个 edge token 中间（如 `cap trim-start alphabetic`）
            if edge_toks.len() == 1 {
                seen_edge = true;
            }
            trim = Some(t);
        } else {
            if seen_edge {
                return None;
            }
            edge_toks.push(tok);
        }
    }

    let edge = if edge_toks.is_empty() {
        TextBoxEdgeValue::Auto
    } else {
        TextBoxEdgeValue::parse(&edge_toks.join(" "))?
    };

    let trim = trim.unwrap_or(TextBoxTrimValue::TrimBoth);
    Some((trim, edge))
}

/// 序列化 `text-box` 简写计算值（CSS Inline 3 §4.3）。
pub fn serialize_text_box_shorthand(trim: TextBoxTrimValue, edge: TextBoxEdgeValue) -> String {
    match (trim, edge) {
        (TextBoxTrimValue::None, TextBoxEdgeValue::Auto) => "normal".to_string(),
        (t, TextBoxEdgeValue::Auto) => t.as_css_str().to_string(),
        (TextBoxTrimValue::TrimBoth, e) => e.to_css_string(),
        (t, e) => format!("{} {}", t.as_css_str(), e.to_css_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_and_serialize_text_box_edge() {
        assert_eq!(
            TextBoxEdgeValue::parse("auto")
                .map(TextBoxEdgeValue::to_css_string)
                .as_deref(),
            Some("auto")
        );
        assert_eq!(
            TextBoxEdgeValue::parse("text text")
                .map(TextBoxEdgeValue::to_css_string)
                .as_deref(),
            Some("text")
        );
        assert_eq!(
            TextBoxEdgeValue::parse("cap text")
                .map(TextBoxEdgeValue::to_css_string)
                .as_deref(),
            Some("cap")
        );
        assert_eq!(
            TextBoxEdgeValue::parse("ex text")
                .map(TextBoxEdgeValue::to_css_string)
                .as_deref(),
            Some("ex")
        );
        assert_eq!(
            TextBoxEdgeValue::parse("text alphabetic")
                .map(TextBoxEdgeValue::to_css_string)
                .as_deref(),
            Some("alphabetic")
        );
        assert_eq!(
            TextBoxEdgeValue::parse("cap alphabetic")
                .map(TextBoxEdgeValue::to_css_string)
                .as_deref(),
            Some("cap alphabetic")
        );
        assert_eq!(TextBoxEdgeValue::parse("alphabetic cap"), None);
        assert_eq!(TextBoxEdgeValue::parse("leading"), None);
    }

    #[test]
    fn parse_and_serialize_text_box_shorthand() {
        let roundtrip = |s: &str| {
            let (t, e) = parse_text_box_shorthand(s)?;
            Some(serialize_text_box_shorthand(t, e))
        };
        assert_eq!(roundtrip("normal").as_deref(), Some("normal"));
        assert_eq!(roundtrip("none").as_deref(), Some("normal"));
        assert_eq!(roundtrip("none auto").as_deref(), Some("normal"));
        assert_eq!(roundtrip("auto").as_deref(), Some("trim-both"));
        assert_eq!(roundtrip("text").as_deref(), Some("text"));
        assert_eq!(roundtrip("trim-both text").as_deref(), Some("text"));
        assert_eq!(
            roundtrip("cap alphabetic trim-start").as_deref(),
            Some("trim-start cap alphabetic")
        );
        assert_eq!(roundtrip("none cap text").as_deref(), Some("none cap"));
        assert_eq!(roundtrip("cap trim-start alphabetic"), None);
    }
}
