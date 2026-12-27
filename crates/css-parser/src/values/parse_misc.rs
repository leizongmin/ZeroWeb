//! 杂项 CSS 属性值解析（display/position/flex/text/font 等枚举解析器）。
//!
//! 这些解析器历史上积累在 color.rs 中（与颜色无关），按 run-rules §5 文件大小控制
//! 拆分到此独立模块。仅依赖 types.rs 的枚举类型，自包含。

use super::*;

/// k383⑭ bin 指纹（blockification 表单源＋(1,6) 两词修正＝串棱通道；#[used] 防 DCE）。
#[used]
#[allow(dead_code)]
static K38314_BLOCKIFY_FACE: [u8; 25] = *b"ZW-K38314-BLOCKIFY-ARM-01";

/// 解析 CSS display 属性值。
///
/// 委托 [`parse_display_canonical`] 取布局近似枚举（`parse_basic` 侧旧 fast-path
/// 同表已收编单点，R3991 run-in 臂含内）。
pub fn parse_display(value: &str) -> Option<DisplayValue> {
    parse_display_canonical(value).map(|(_, v)| v)
}

/// 解析 CSS display 值为 `(canonical 串, 布局近似枚举)` 双出口。
///
/// 串为 css-display-3 §serialization canonical 形——等价短形折叠（`block flow`→
/// `block`、`inline flex`→`inline-flex`、`block flow-root list-item`→
/// `flow-root list-item`、`inline ruby`→`ruby`），供 CSSOM 写面 decl 归一与 gCS
/// 串保真消费；枚举收敛既有变体（组合形按 outside/list-item 语义近似——
/// inline-level list item、ruby 系布局系既有建模缺口，近似严格优于声明被丢）。
/// 合法域（css-display-3 §2 语法）：单值独占类（box none/contents、internal
/// table 8＋ruby 4、legacy 4）、`<display-outside> || <display-inside>` 组合
///（outside∈{block,inline,run-in}、inside∈{flow,flow-root,table,flex,grid,ruby}，
/// `||` 顺序无关）、`<display-listitem>`＝outside? && [flow|flow-root]? &&
/// list-item。`None`＝非法（独占类组合、outside/inside/list-item 槽位重复、
/// list-item 与 table/flex/grid/ruby 同现、>3 词元、未知词元）。CSS-wide keyword
/// 与 var() 由调用方先处理。https://drafts.csswg.org/css-display-3/#display-property
pub fn parse_display_canonical(value: &str) -> Option<(String, DisplayValue)> {
    let lower = value.trim().to_ascii_lowercase();
    let toks: Vec<&str> = lower.split_whitespace().collect();
    if toks.is_empty() || toks.len() > 3 {
        return None;
    }
    // 槽位收集；独占类（box/internal/legacy）出现即须整值单词（css-display-3 §2：
    // 该三类不在 `||` 组合文法内）。
    let mut outside: Option<u8> = None; // 0=block 1=inline 2=run-in
    // 6=grid-lanes（css-grid-3 lanes 容器 inside 型；枚举近似 Grid，见
    // canonical_serialize 刀k379 注）。
    let mut inside: Option<u8> = None; // 0=flow 1=flow-root 2=table 3=flex 4=grid 5=ruby 6=grid-lanes
    let mut list_item = false;
    for t in &toks {
        let o = match *t {
            "block" => Some(0u8),
            "inline" => Some(1u8),
            "run-in" => Some(2u8),
            _ => None,
        };
        if let Some(v) = o {
            if outside.replace(v).is_some() {
                return None;
            }
            continue;
        }
        let i = match *t {
            "flow" => Some(0u8),
            "flow-root" => Some(1u8),
            "table" => Some(2u8),
            "flex" => Some(3u8),
            "grid" => Some(4u8),
            "ruby" => Some(5u8),
            "grid-lanes" => Some(6u8),
            _ => None,
        };
        if let Some(v) = i {
            if inside.replace(v).is_some() {
                return None;
            }
            continue;
        }
        if *t == "list-item" {
            if list_item {
                return None;
            }
            list_item = true;
            continue;
        }
        // 独占类或未知词元：独占类仅单词整值合法，未知词元恒拒。
        if toks.len() != 1 {
            return None;
        }
        return exclusive_display_word(t);
    }
    // <display-listitem> 域门：list-item 只配 outside∈{block,inline,run-in}+缺省、
    // inside∈{flow,flow-root}+缺省；table/flex/grid/ruby/grid-lanes 同现非法
    //（invalid 表锚：list-item table / flex list-item / list-item ruby）。
    if list_item && matches!(inside, Some(2..=6)) {
        return None;
    }
    // 单值 `flow`：串折叠 `block`（css-display-3 单 inside 值等价形），枚举保留
    // 既有 Flow 变体——布局 converter 映射臂已 block 级等价（tests_1 钉测锁定
    // parse_display("flow")==Flow，不变既有布局分派）。
    if toks.len() == 1 && outside.is_none() && inside == Some(0) && !list_item {
        return Some(("block".to_string(), DisplayValue::Flow));
    }
    let (s, v) = canonical_serialize(outside, inside, list_item);
    // 组合形串捕获进 Canonical 变体（串保真随值走；布局侧 layout_fallback 降级）。
    // 单词 canonical（组合缺省折叠后单词：`block flow`→`block`）保留原变体直映。
    // k383⑭ lanes 豁免：`inline grid-lanes` 精确形不翻 Canonical——枚举保持 Grid
    // 直映（布局分派 15 站点全链不动，k379 (1,6) FIXME 前半兑现），串保真走
    // apply.rs 串棱字段承载。其余组合（`run-in grid-lanes` 等）照旧 Canonical
    // 捕获，layout_fallback 沿 outside/inside 既有优先级降级。
    let v = if s.contains(' ') && s != "inline grid-lanes" {
        DisplayValue::Canonical(s.clone().into_boxed_str())
    } else {
        v
    };
    Some((s, v))
}

/// display 独占类单词（box/internal/legacy）→ `(canonical 串, 枚举)`。
/// ruby 系 internal 无布局变体，近似 Inline（串保真走 canonical 串出口）。
fn exclusive_display_word(t: &str) -> Option<(String, DisplayValue)> {
    let v = match t {
        "none" => DisplayValue::None,
        "contents" => DisplayValue::Contents,
        "inline-block" => DisplayValue::InlineBlock,
        "inline-table" => DisplayValue::InlineTable,
        "inline-flex" => DisplayValue::InlineFlex,
        "inline-grid" => DisplayValue::InlineGrid,
        // 刀k379：lanes 容器 inline 单词形（css-grid-3 §grid-lanes-containers；
        // 枚举近似 Grid，canonical_serialize (1,6) 臂 FIXME 同源）。
        "inline-grid-lanes" => DisplayValue::Grid,
        "table-row" => DisplayValue::TableRow,
        "table-cell" => DisplayValue::TableCell,
        "table-caption" => DisplayValue::TableCaption,
        "table-column" => DisplayValue::TableColumn,
        "table-column-group" => DisplayValue::TableColumnGroup,
        "table-row-group" => DisplayValue::TableRowGroup,
        "table-header-group" => DisplayValue::TableHeaderGroup,
        "table-footer-group" => DisplayValue::TableFooterGroup,
        // ruby 域 5 词串保真（k238 computed 残红）：engine 无 ruby 布局，Inline 近似
        // 由 converter/layout_fallback 承担（"ruby*"→else→Inline 分派不变），枚举存
        // Canonical 保 gCS 串回读原词（css-display-3 §serialization）。
        "ruby" | "ruby-base" | "ruby-text" | "ruby-base-container" | "ruby-text-container" => {
            DisplayValue::Canonical(t.to_string().into_boxed_str())
        }
        _ => return None,
    };
    Some((t.to_string(), v))
}

/// 组合形 canonical 序列化＋近似枚举（css-display-3 §serialization 等价短形表）。
/// 缺省补全：inside 缺省 flow；outside 缺省按 inside 折叠（ruby→inline，其余→
/// block）。`block ruby` 系无短形保留两词；run-in 组合无短形保留两词（run-in
/// 殿前）。串层单值 `flow` 折叠为 `block`（枚举层保留既有 Flow 变体——布局
/// converter 映射臂已 block 级等价，既有钉测锁定）。
fn canonical_serialize(outside: Option<u8>, inside: Option<u8>, li: bool) -> (String, DisplayValue) {
    let o = outside.unwrap_or(if inside == Some(5) { 1 } else { 0 });
    let i = inside.unwrap_or(0);
    if li {
        // 合法性门已滤 inside∈{2..=5}，此处只余 0/1。
        return match (o, i) {
            (1, 0) => ("inline list-item".to_string(), DisplayValue::ListItem),
            (1, 1) => ("inline flow-root list-item".to_string(), DisplayValue::ListItem),
            (2, 0) => ("run-in list-item".to_string(), DisplayValue::ListItem),
            (2, 1) => ("run-in flow-root list-item".to_string(), DisplayValue::ListItem),
            // (0, 1)：`block flow-root list-item` 折叠 block；其余（block/flow 缺省）
            // 短形即 `list-item`
            (0, 1) => ("flow-root list-item".to_string(), DisplayValue::ListItem),
            _ => ("list-item".to_string(), DisplayValue::ListItem),
        };
    }
    match (o, i) {
        (0, 0) => ("block".to_string(), DisplayValue::Block),
        (1, 0) => ("inline".to_string(), DisplayValue::Inline),
        (2, 0) => ("run-in".to_string(), DisplayValue::RunIn),
        // outside=block：block 省略（ruby 例外保留两词——无 block-ruby 短形）
        (0, 1) => ("flow-root".to_string(), DisplayValue::FlowRoot),
        (0, 2) => ("table".to_string(), DisplayValue::Table),
        (0, 3) => ("flex".to_string(), DisplayValue::Flex),
        (0, 4) => ("grid".to_string(), DisplayValue::Grid),
        (0, 5) => ("block ruby".to_string(), DisplayValue::Block),
        // 刀k379（wptfyi-css，2026-12-14）：inside=6 grid-lanes（css-grid-3
        // lanes 容器 display 值）。枚举近似 Grid——taffy 无 masonry/lane 打包
        // 布局，lane 轴计算轨按既有 grid 轨道算法近似（单轨列表/单项页两语义
        // 等价）；布局分派复用 Display::Grid 全链（converter/树构建/gCS resolved
        // track 通道均以枚举 Grid 为门，零新改动）。FIXME: masonry 打包布局实现
        // 后换专用枚举变体并保 gCS display 串回读原词（现 gCS display 枚举读出
        // "grid"，串保真仅 decl 归一出口）。
        // https://drafts.csswg.org/css-grid-3/#grid-lanes-containers
        (0, 6) => ("grid-lanes".to_string(), DisplayValue::Grid),
        // outside=inline：inside∈{flow-root,table,flex,grid} 折叠 legacy 短形
        (1, 1) => ("inline-block".to_string(), DisplayValue::InlineBlock),
        (1, 2) => ("inline-table".to_string(), DisplayValue::InlineTable),
        (1, 3) => ("inline-flex".to_string(), DisplayValue::InlineFlex),
        (1, 4) => ("inline-grid".to_string(), DisplayValue::InlineGrid),
        // (1,5)：`inline ruby` 折叠 `ruby`；枚举 Canonical 保串（同 exclusive ruby 臂）
        (1, 5) => ("ruby".to_string(), DisplayValue::Canonical("ruby".into())),
        // (1,6)：`inline grid-lanes` 两词不折叠（css-grid-3 grid-lanes 值无
        // css-display-3 legacy 短形注册——WPT tentative display-computed/
        // display-valid 期望回读两词原形；k383⑭ 由 "inline-grid-lanes" 折叠形
        // 修正。枚举近似 Grid，同 (0,6) FIXME）。
        (1, 6) => ("inline grid-lanes".to_string(), DisplayValue::Grid),
        // run-in 组合：`run-in flow` 短形即 `run-in`（(2,0) 已收）；其余两词全保
        _ => {
            let word = ["flow", "flow-root", "table", "flex", "grid", "ruby", "grid-lanes"][i as usize];
            let v = match i {
                1 => DisplayValue::FlowRoot,
                2 => DisplayValue::Table,
                3 => DisplayValue::Flex,
                4 => DisplayValue::Grid,
                6 => DisplayValue::Grid,
                _ => DisplayValue::RunIn,
            };
            (format!("run-in {word}"), v)
        }
    }
}

/// 解析 CSS position 属性值。
pub fn parse_position(value: &str) -> Option<PositionValue> {
    match value.trim().to_ascii_lowercase().as_str() {
        "static" => Some(PositionValue::Static),
        "relative" => Some(PositionValue::Relative),
        "absolute" => Some(PositionValue::Absolute),
        "fixed" => Some(PositionValue::Fixed),
        "sticky" => Some(PositionValue::Sticky),
        _ => None,
    }
}

/// 解析 CSS overflow 属性值。
pub fn parse_overflow(value: &str) -> Option<OverflowValue> {
    match value.trim().to_ascii_lowercase().as_str() {
        "visible" => Some(OverflowValue::Visible),
        "hidden" => Some(OverflowValue::Hidden),
        "scroll" => Some(OverflowValue::Scroll),
        "auto" => Some(OverflowValue::Auto),
        "clip" => Some(OverflowValue::Clip),
        _ => None,
    }
}

/// 解析 CSS overflow-clip-margin 值（CSS Overflow 3 §3）。
///
/// 文法 `<visual-box> || <length>`——box ∈ {content-box, padding-box, border-box}
///（缺省 padding-box）+ length（缺省 0px）。`||` = 二者任意顺序、各至多一次。
/// 非法值（>2 token / 重复 box / 重复 length / 未知 token / length 不可解析）→ None
///（整条声明按解析错误丢）。driving: css-overflow/overflow-clip-margin-*。
pub fn parse_overflow_clip_margin(value: &str) -> Option<OverflowClipMarginValue> {
    let parts: Vec<&str> = value.split_whitespace().collect();
    if parts.is_empty() {
        return None;
    }
    if parts.len() > 2 {
        return None;
    }
    let mut box_kind: Option<OverflowClipMarginBox> = None;
    let mut length: Option<LengthValue> = None;
    for p in parts {
        match p.trim() {
            "content-box" if box_kind.is_none() => box_kind = Some(OverflowClipMarginBox::ContentBox),
            "padding-box" if box_kind.is_none() => box_kind = Some(OverflowClipMarginBox::PaddingBox),
            "border-box" if box_kind.is_none() => box_kind = Some(OverflowClipMarginBox::BorderBox),
            _ => {
                if length.is_some() {
                    return None;
                }
                let parsed = parse_length(p)?;
                if !overflow_clip_margin_length_is_valid(p, &parsed) {
                    return None;
                }
                length = Some(parsed);
            }
        }
    }
    Some(OverflowClipMarginValue {
        box_kind: box_kind.unwrap_or(OverflowClipMarginBox::PaddingBox),
        length: length.unwrap_or(LengthValue::Px(0.0)),
    })
}

fn overflow_clip_margin_length_is_valid(raw: &str, value: &LengthValue) -> bool {
    if matches!(
        raw.trim().to_ascii_lowercase().as_str(),
        "thin" | "medium" | "thick" | "auto" | "min-content" | "max-content" | "fit-content"
    ) {
        return false;
    }
    match value {
        LengthValue::Px(v)
        | LengthValue::Em(v)
        | LengthValue::Ex(v)
        | LengthValue::Rex(v)
        | LengthValue::Cap(v)
        | LengthValue::Rcap(v)
        | LengthValue::Rem(v)
        | LengthValue::Vh(v)
        | LengthValue::Vw(v)
        | LengthValue::Vmin(v)
        | LengthValue::Vmax(v)
        | LengthValue::Ch(v)
        | LengthValue::Rch(v)
        | LengthValue::Ic(v)
        | LengthValue::Ric(v) => v.is_finite() && *v >= 0.0,
        LengthValue::Calc(_) => true,
        _ => false,
    }
}

/// 解析 CSS float 属性值。
pub fn parse_float(value: &str) -> Option<FloatValue> {
    match value.trim().to_lowercase().as_str() {
        "none" => Some(FloatValue::None),
        "left" => Some(FloatValue::Left),
        "right" => Some(FloatValue::Right),
        "inline-start" => Some(FloatValue::InlineStart),
        "inline-end" => Some(FloatValue::InlineEnd),
        _ => None,
    }
}

/// 解析 CSS clear 属性值。
pub fn parse_clear(value: &str) -> Option<ClearValue> {
    match value.trim().to_lowercase().as_str() {
        "none" => Some(ClearValue::None),
        "left" => Some(ClearValue::Left),
        "right" => Some(ClearValue::Right),
        "both" => Some(ClearValue::Both),
        "inline-start" => Some(ClearValue::InlineStart),
        "inline-end" => Some(ClearValue::InlineEnd),
        _ => None,
    }
}

/// 解析 CSS list-style-type 属性值。
pub fn parse_list_style_type(value: &str) -> Option<ListStyleTypeValue> {
    // list-style-type: <string>（CSS Lists 3）：引号字符串作为固定标记文本（每个 li 同值）。
    // 须在 keyword match 之前处理（引号起始的值非合法 ident，会落入 _ 被 is_custom_counter_name
    // 拒绝丢失）。支持 "..." 与 '...'，空串合法（无标记）。
    let trimmed = value.trim();
    if trimmed.len() >= 2
        && ((trimmed.starts_with('"') && trimmed.ends_with('"'))
            || (trimmed.starts_with('\'') && trimmed.ends_with('\'')))
    {
        return Some(ListStyleTypeValue::String(trimmed[1..trimmed.len() - 1].to_string()));
    }
    match value.trim().to_lowercase().as_str() {
        "disc" => Some(ListStyleTypeValue::Disc),
        "circle" => Some(ListStyleTypeValue::Circle),
        "square" => Some(ListStyleTypeValue::Square),
        "decimal" => Some(ListStyleTypeValue::Decimal),
        "decimal-leading-zero" => Some(ListStyleTypeValue::DecimalLeadingZero),
        "lower-roman" => Some(ListStyleTypeValue::LowerRoman),
        "upper-roman" => Some(ListStyleTypeValue::UpperRoman),
        "lower-alpha" | "lower-latin" => Some(ListStyleTypeValue::LowerAlpha),
        "upper-alpha" | "upper-latin" => Some(ListStyleTypeValue::UpperAlpha),
        "lower-greek" => Some(ListStyleTypeValue::LowerGreek),
        "persian" => Some(ListStyleTypeValue::Persian),
        // CSS Counter Styles 3 §6.1：armenian 是 upper-armenian 的别名（大写亚美尼亚数字）。
        "armenian" | "upper-armenian" => Some(ListStyleTypeValue::Armenian),
        "lower-armenian" => Some(ListStyleTypeValue::LowerArmenian),
        "georgian" => Some(ListStyleTypeValue::Georgian),
        "hebrew" => Some(ListStyleTypeValue::Hebrew),
        "arabic-indic" => Some(ListStyleTypeValue::ArabicIndic),
        // R2471：CSS Counter Styles 3 §6.1 预定义 numeric system（十进制位数字替换）。
        "devanagari" => Some(ListStyleTypeValue::Devanagari),
        "bengali" => Some(ListStyleTypeValue::Bengali),
        "gujarati" => Some(ListStyleTypeValue::Gujarati),
        "gurmukhi" => Some(ListStyleTypeValue::Gurmukhi),
        "kannada" => Some(ListStyleTypeValue::Kannada),
        "malayalam" => Some(ListStyleTypeValue::Malayalam),
        "tamil" => Some(ListStyleTypeValue::Tamil),
        "telugu" => Some(ListStyleTypeValue::Telugu),
        "oriya" => Some(ListStyleTypeValue::Oriya),
        "mongolian" => Some(ListStyleTypeValue::Mongolian),
        "tibetan" => Some(ListStyleTypeValue::Tibetan),
        "thai" => Some(ListStyleTypeValue::Thai),
        "lao" => Some(ListStyleTypeValue::Lao),
        "khmer" => Some(ListStyleTypeValue::Khmer),
        "myanmar" => Some(ListStyleTypeValue::Myanmar),
        // R2472：cjk-decimal（CJK ideographic digits，非连续 lookup）。cambodian ≡ khmer 别名。
        "cjk-decimal" => Some(ListStyleTypeValue::CjkDecimal),
        // R4316：ethiopic-numeric（§6.1 专有算法，位对 + ፻/፼）。
        "cambodian" => Some(ListStyleTypeValue::Khmer),
        "ethiopic-numeric" => Some(ListStyleTypeValue::EthiopicNumeric),
        // R3835：CSS Counter Styles 3 §6.2 limited CJK/日/韩预定义 + §6.1 fixed 日文假名
        //（cyclic 地支/天干、alphabetic 假名）。
        "japanese-informal" => Some(ListStyleTypeValue::JapaneseInformal),
        "japanese-formal" => Some(ListStyleTypeValue::JapaneseFormal),
        "simp-chinese-informal" => Some(ListStyleTypeValue::SimpChineseInformal),
        "simp-chinese-formal" => Some(ListStyleTypeValue::SimpChineseFormal),
        "trad-chinese-informal" => Some(ListStyleTypeValue::TradChineseInformal),
        "trad-chinese-formal" => Some(ListStyleTypeValue::TradChineseFormal),
        "korean-hangul-formal" => Some(ListStyleTypeValue::KoreanHangulFormal),
        "korean-hanja-informal" => Some(ListStyleTypeValue::KoreanHanjaInformal),
        "korean-hanja-formal" => Some(ListStyleTypeValue::KoreanHanjaFormal),
        "cjk-earthly-branch" => Some(ListStyleTypeValue::CjkEarthlyBranch),
        "cjk-heavenly-stem" => Some(ListStyleTypeValue::CjkHeavenlyStem),
        "hiragana" => Some(ListStyleTypeValue::Hiragana),
        "hiragana-iroha" => Some(ListStyleTypeValue::HiraganaIroha),
        "katakana" => Some(ListStyleTypeValue::Katakana),
        "katakana-iroha" => Some(ListStyleTypeValue::KatakanaIroha),
        // https://drafts.csswg.org/css-counter-styles-3/#disclosure-open
        "disclosure-open" => Some(ListStyleTypeValue::DisclosureOpen),
        "disclosure-closed" => Some(ListStyleTypeValue::DisclosureClosed),
        "none" => Some(ListStyleTypeValue::None),
        _ => {
            // R2392：非 builtin 的 `<custom-ident>` 视为自定义计数器样式名（@counter-style）。
            // 渲染时查 CounterStyleRegistry，未命中走 fallback（默认 decimal）。
            // CSS-wide 关键字（inherit/initial/unset/revert/revert-layer）不应到此（cascade
            // 已解析），但防御性排除；非法 token（数字起始/空）→ None（声明丢弃）。
            // kill-switch `ZW_COUNTER_STYLE=0`（default-on）：关闭则不识别自定义名 → None
            // → 声明丢弃 → 回退 builtin decimal（旧行为，零回归）。
            if std::env::var("ZW_COUNTER_STYLE").as_deref() == Ok("0") {
                return None;
            }
            let name = value.trim();
            if is_custom_counter_name(name) {
                Some(ListStyleTypeValue::Custom(name.to_string()))
            } else {
                None
            }
        }
    }
}

/// 判定字符串是否为合法的自定义计数器样式名（CSS `<custom-ident>`，CSS Counter Styles 3）。
/// driving: R2392。允许字母/连字符起始 + 字母数字连字符；排除 CSS-wide 关键字与 `none`。
fn is_custom_counter_name(s: &str) -> bool {
    if s.is_empty() {
        return false;
    }
    // 排除 CSS-wide 关键字（防御；正常经 cascade 已不至此）。
    if matches!(
        s.to_ascii_lowercase().as_str(),
        "initial" | "inherit" | "unset" | "revert" | "revert-layer" | "none" | "default"
    ) {
        return false;
    }
    // 首字符须为字母或连字符（CSS ident-start）；余下为 ident 字符。
    let first = s.chars().next().unwrap();
    if !(first.is_ascii_alphabetic() || first == '-' || first == '_') {
        return false;
    }
    s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// 解析 CSS list-style-position 属性值。
pub fn parse_list_style_position(value: &str) -> Option<ListStylePositionValue> {
    match value.trim().to_lowercase().as_str() {
        "outside" => Some(ListStylePositionValue::Outside),
        "inside" => Some(ListStylePositionValue::Inside),
        _ => None,
    }
}

/// 解析 CSS `<number>` 词元（css-syntax-3 §consume a number 全串消费形）：
/// 可选符号 → 整数位（可空）→（`.` 后随数字才消费小数位）→（`e`/`E` + 可选
/// 符号 + 至少一数字才消费指数），余下任意字符 = 非单 number 词元拒。
/// 与 Rust `parse::<f64>` 的差异正是 CSSOM 写面 invalid 语料钉面：`1.`/`5.`
///（尾点无数字）、`1.e2`（指数前小数位空）Rust 收而 CSS 拒——尾点按词法成
/// delim 词元，整值非单 number 词元。
/// https://drafts.csswg.org/css-syntax-3/#consume-a-number
/// https://drafts.csswg.org/css-values-4/#numbers
pub fn parse_css_number_token(s: &str) -> Option<f64> {
    let b = s.as_bytes();
    let mut i = 0;
    if matches!(b.first(), Some(b'+') | Some(b'-')) {
        i += 1;
    }
    let digits = |i: &mut usize| -> usize {
        let start = *i;
        while *i < b.len() && b[*i].is_ascii_digit() {
            *i += 1;
        }
        *i - start
    };
    let mut digit_count = digits(&mut i);
    // `.` 仅在后随数字时进入 number（`1.` 尾点残 delim 词元整值非法）。
    if i + 1 < b.len() && b[i] == b'.' && b[i + 1].is_ascii_digit() {
        i += 1;
        digit_count += digits(&mut i);
    }
    if digit_count == 0 {
        return None;
    }
    if i < b.len() && matches!(b[i], b'e' | b'E') {
        let mut j = i + 1;
        if matches!(b.get(j), Some(b'+') | Some(b'-')) {
            j += 1;
        }
        if digits(&mut j) > 0 {
            i = j;
        }
    }
    if i != b.len() {
        return None;
    }
    let v: f64 = s.parse().ok()?;
    v.is_finite().then_some(v)
}

/// 解析 CSS `<integer>` 词元（css-syntax-3 §consume a number 整数形——可选
/// 符号 + 纯数字全串消费）：`.5`/`1.0`/`1.` 等非整词元拒。
/// https://drafts.csswg.org/css-syntax-3/#consume-a-number
/// https://drafts.csswg.org/css-values-4/#integers
pub fn parse_css_integer_token(s: &str) -> Option<i64> {
    let t = s.strip_prefix(['+', '-']).unwrap_or(s);
    if t.is_empty() || !t.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    s.parse::<i64>().ok()
}

/// 解析 CSS flex-direction 属性值。
pub fn parse_flex_direction(value: &str) -> Option<FlexDirectionValue> {
    match value.trim().to_ascii_lowercase().as_str() {
        "row" => Some(FlexDirectionValue::Row),
        "row-reverse" => Some(FlexDirectionValue::RowReverse),
        "column" => Some(FlexDirectionValue::Column),
        "column-reverse" => Some(FlexDirectionValue::ColumnReverse),
        _ => None,
    }
}

/// 解析 CSS flex-wrap 属性值。
///
/// css-flexbox-2 §5.2 grammar `nowrap | [ wrap | wrap-reverse ] || balance`（刀 k38414）：
/// `||` 允许 wrap 关键字与 balance 任意顺序组合（`wrap balance` / `balance wrap` /
/// `wrap-reverse balance` 等）；balance 单独出现按 wrap＋balance。`nowrap` 不在
/// `||` 组内、与 balance 互斥——`nowrap balance` 整值非法（刀 k38416，
/// WPT css-flexbox-2 flex-wrap-invalid oracle）。
pub fn parse_flex_wrap(value: &str) -> Option<FlexWrapParsed> {
    let mut wrap: Option<FlexWrapValue> = None;
    let mut balance = false;
    for token in value.trim().to_ascii_lowercase().split_whitespace() {
        match token {
            "nowrap" if wrap.is_none() => wrap = Some(FlexWrapValue::Nowrap),
            "wrap" if wrap.is_none() => wrap = Some(FlexWrapValue::Wrap),
            "wrap-reverse" if wrap.is_none() => wrap = Some(FlexWrapValue::WrapReverse),
            "balance" if !balance => balance = true,
            // 重复或未知 token：按整值非法（css-values §comb ||）
            _ => return None,
        }
    }
    if balance && wrap == Some(FlexWrapValue::Nowrap) {
        // nowrap｜balance 互斥（§5.2 grammar nowrap 分支不在 || 组内）
        return None;
    }
    if !balance && wrap.is_none() {
        return None;
    }
    Some(FlexWrapParsed {
        wrap: wrap.unwrap_or(FlexWrapValue::Wrap),
        balance,
    })
}

/// 解析 CSS flex-flow 简写值。
///
/// css-flexbox-2 §5.3 grammar `<'flex-direction'> || <'flex-wrap'>`（刀 k38416）。
/// `||` 的分量按引用文法单元连续匹配（css-values-3 §comb || ：分量内部 token
/// 序列不可跨分量交错）——`wrap row balance` 中 `<'flex-wrap'>` 只能连续吞
/// `wrap`（余 `row balance` 非 direction）或 `balance`（余 `row wrap` 同理），
/// 故整值非法。算法：枚举连续子串试 [`parse_flex_wrap`]，余 token 须为空或
/// 单个 direction 关键字；两分量皆可省略——wrap 分量空窗口（纯 direction 形）
/// 兜底在后。方向省略按初值 row，wrap 省略按初值 nowrap。
pub fn parse_flex_flow(value: &str) -> Option<FlexFlowParsed> {
    let lowered = value.trim().to_ascii_lowercase();
    let tokens: Vec<&str> = lowered.split_whitespace().collect();
    if tokens.is_empty() {
        return None;
    }
    for start in 0..tokens.len() {
        for end in (start + 1)..=tokens.len() {
            let window = tokens[start..end].join(" ");
            let Some(wrap) = parse_flex_wrap(&window) else {
                continue;
            };
            let rest: Vec<&str> = tokens[..start].iter().chain(tokens[end..].iter()).copied().collect();
            match rest.as_slice() {
                [] => {
                    return Some(FlexFlowParsed {
                        direction: FlexDirectionValue::Row,
                        wrap,
                    });
                }
                [d] => {
                    let Some(direction) = parse_flex_direction(d) else {
                        continue;
                    };
                    return Some(FlexFlowParsed { direction, wrap });
                }
                _ => continue,
            }
        }
    }
    // wrap 分量空窗口：纯 direction 形（`column` 等单关键字，§5.3 `||` 分量可省略）；
    // wrap 省略按初值 nowrap（§5.2「If neither are specified…」balance 例外外的初值）
    let direction = parse_flex_direction(&lowered)?;
    Some(FlexFlowParsed {
        direction,
        wrap: FlexWrapParsed {
            wrap: FlexWrapValue::Nowrap,
            balance: false,
        },
    })
}

/// css-flexbox-2 §6.1 flex-line-count 属性值：`<integer [1,∞]>`（刀 k38414）。
/// 范围标注为合法性约束，越界整值（0/负）按整值非法。
pub fn parse_flex_line_count(value: &str) -> Option<u32> {
    let n: u32 = value.trim().parse().ok()?;
    (n >= 1).then_some(n)
}

/// 解析 CSS justify-content / align-items / align-self 属性值。
pub fn parse_alignment(value: &str) -> Option<AlignmentValue> {
    let lower = value.trim().to_ascii_lowercase();
    // css-align-3 §overflow-values：`<overflow-position>? <self-position>`——`safe`/
    // `unsafe` 前缀仅可与位置关键字组合（start/end/flex-start/flex-end/center）；
    // `safe stretch`/`safe space-between` 等按消费方 grammar 非法（guideline #1 共享
    // parser 不放宽消费方值域）。`unsafe <position>` 与裸 `<position>` 同义
    //（Unsafe 为默认），modifier 丢弃；`safe` 前缀保留为 Safe* 变体由布局侧回退。
    // driving: flexbox-safe-overflow-position-001（R5401）。
    if lower.starts_with("safe ") || lower.starts_with("unsafe ") {
        let safe = lower.starts_with("safe ");
        let keyword = |name: &str| {
            if safe {
                match name {
                    "start" => Some(AlignmentValue::SafeStart),
                    "end" => Some(AlignmentValue::SafeEnd),
                    "flex-start" => Some(AlignmentValue::SafeFlexStart),
                    "flex-end" => Some(AlignmentValue::SafeFlexEnd),
                    "center" => Some(AlignmentValue::SafeCenter),
                    _ => None,
                }
            } else {
                // unsafe 前缀同样仅可与位置关键字组合，与裸位置关键字同义。
                match name {
                    "start" => Some(AlignmentValue::Start),
                    "end" => Some(AlignmentValue::End),
                    "flex-start" => Some(AlignmentValue::FlexStart),
                    "flex-end" => Some(AlignmentValue::FlexEnd),
                    "center" => Some(AlignmentValue::Center),
                    _ => None,
                }
            }
        };
        // `safe `=5 字符、`unsafe `=7 字符，按实际前缀长度截取关键字段。
        let prefix_len = if safe { 5 } else { 7 };
        return keyword(lower[prefix_len..].trim());
    }
    parse_alignment_keyword(&lower)
}

/// 按属性上下文解析对齐值：在共享关键字之外放行各属性的专属值。
///
/// css-align-3 grammar 差异（§5.3/§3.4）：
/// - `left`/`right`（物理对齐）仅 justify-content/justify-items/justify-self
///   受理；align-items/align-self 不受理。
/// - `self-start`/`self-end`（item-relative 对齐）仅 align-items/align-self/
///   justify-items/justify-self 受理；justify-content 不受理（其 grammar 只收
///   content-position/content-distribution）。
pub fn parse_alignment_for(property: &str, value: &str) -> Option<AlignmentValue> {
    let lower = value.trim().to_ascii_lowercase();
    let extra = |name: &str| -> Option<AlignmentValue> {
        match name {
            "self-start"
                if matches!(
                    property,
                    "align-items" | "align-self" | "justify-items" | "justify-self"
                ) =>
            {
                Some(AlignmentValue::SelfStart)
            }
            "self-end"
                if matches!(
                    property,
                    "align-items" | "align-self" | "justify-items" | "justify-self"
                ) =>
            {
                Some(AlignmentValue::SelfEnd)
            }
            "left" if matches!(property, "justify-content" | "justify-items" | "justify-self") => {
                Some(AlignmentValue::Left)
            }
            "right" if matches!(property, "justify-content" | "justify-items" | "justify-self") => {
                Some(AlignmentValue::Right)
            }
            _ => None,
        }
    };
    // `safe`/`unsafe` 前缀臂（刀 k366：属性上下文感知）——css-align-3
    // §overflow-values `<overflow-position>? <position>`：overflow 修饰的
    // 计算值保形（css-align parsing 语料钉面 `unsafe end`→`unsafe end`、
    // `safe flex-start`→`safe flow-start`）；轴专属组合在此收紧（共享 parser
    // 总比消费方 grammar 宽——overflow?normal/self-* 仅 item/self 轴、
    // overflow?left/right 仅 justify-content；无属性上下文的
    // [`parse_alignment`] 维持 unsafe 丢弃，R5401 泛型契约不变）。
    if lower.starts_with("safe ") || lower.starts_with("unsafe ") {
        let safe = lower.starts_with("safe ");
        let keyword = lower[if safe { 5 } else { 7 }..].trim();
        // 裸位置/分布关键字 + flow 别名（全轴通用槽）。
        let base = match keyword {
            "start" => Some(if safe {
                AlignmentValue::SafeStart
            } else {
                AlignmentValue::Start
            }),
            // unsafe start 无专属变体（语料未钉计算串化形；裸值回退 R5401 契约）。
            "end" => Some(if safe {
                AlignmentValue::SafeEnd
            } else {
                AlignmentValue::UnsafeEnd
            }),
            "center" => Some(if safe {
                AlignmentValue::SafeCenter
            } else {
                AlignmentValue::UnsafeCenter
            }),
            "flex-start" | "flow-start" => Some(if safe {
                AlignmentValue::SafeFlexStart
            } else {
                AlignmentValue::UnsafeFlexStart
            }),
            "flex-end" | "flow-end" => Some(if safe {
                AlignmentValue::SafeFlexEnd
            } else {
                AlignmentValue::UnsafeFlexEnd
            }),
            // overflow?normal/self-end 仅 item/self 轴（content 轴无该文法——
            // place.rs axis 门同域）。
            "normal" if property != "justify-content" => Some(if safe {
                AlignmentValue::SafeNormal
            } else {
                AlignmentValue::UnsafeNormal
            }),
            "self-end" if property != "justify-content" => {
                // safe self-end 保留（语料钉形 `safe self-end`）；unsafe self-end
                // 无专属变体回退拒绝（FIXME: overflow+self-start unsafe 形文法面挂账）。
                if safe { Some(AlignmentValue::SafeSelfEnd) } else { None }
            }
            // overflow?left/right 仅 justify-content（物理对齐非 align 轴文法）。
            "left" if property == "justify-content" => Some(if safe {
                AlignmentValue::SafeLeft
            } else {
                AlignmentValue::UnsafeLeft
            }),
            "right" if property == "justify-content" => {
                // safe right 无专属变体（语料未钉）；unsafe right 保留
                //（justify-content-computed `unsafe right` 钉形）。
                if safe { None } else { Some(AlignmentValue::UnsafeRight) }
            }
            _ => None,
        };
        return base;
    }
    parse_alignment_keyword(&lower).or_else(|| extra(&lower))
}

/// 裸对齐关键字（不含 `safe`/`unsafe` 前缀）。
fn parse_alignment_keyword(value: &str) -> Option<AlignmentValue> {
    match value {
        "auto" => Some(AlignmentValue::Auto),
        // R2383：CSS Box Align 3 normal（justify-content/align-items/align-self 初始值）。
        "normal" => Some(AlignmentValue::Normal),
        "flex-start" => Some(AlignmentValue::FlexStart),
        "flex-end" => Some(AlignmentValue::FlexEnd),
        // 刀 k366：flow-start/flow-end（css-align-3 编辑草案 flow-relative 位置
        // 关键字，本语料代合法输入形；与 flex-* 同义、计算值串化保形——
        // justify-content/align-items-computed `flow-start` 钉面）。
        "flow-start" => Some(AlignmentValue::FlexStart),
        "flow-end" => Some(AlignmentValue::FlexEnd),
        "center" => Some(AlignmentValue::Center),
        "space-between" => Some(AlignmentValue::SpaceBetween),
        "space-around" => Some(AlignmentValue::SpaceAround),
        "space-evenly" => Some(AlignmentValue::SpaceEvenly),
        "stretch" => Some(AlignmentValue::Stretch),
        "start" => Some(AlignmentValue::Start),
        "end" => Some(AlignmentValue::End),
        "baseline" => Some(AlignmentValue::Baseline),
        // css-align-3 §4.2：first baseline 显式形式 ≡ baseline（首基线共享）。
        "first baseline" => Some(AlignmentValue::Baseline),
        "last baseline" => Some(AlignmentValue::LastBaseline),
        _ => None,
    }
}

/// 解析 CSS box-sizing 属性值。
pub fn parse_box_sizing(value: &str) -> Option<BoxSizingValue> {
    match value.trim().to_ascii_lowercase().as_str() {
        "content-box" => Some(BoxSizingValue::ContentBox),
        "border-box" => Some(BoxSizingValue::BorderBox),
        _ => None,
    }
}

/// 解析 CSS visibility 属性值。
pub fn parse_visibility(value: &str) -> Option<VisibilityValue> {
    match value.trim().to_ascii_lowercase().as_str() {
        "visible" => Some(VisibilityValue::Visible),
        "hidden" => Some(VisibilityValue::Hidden),
        "collapse" => Some(VisibilityValue::Collapse),
        _ => None,
    }
}

/// 解析 CSS content-visibility 属性值（CSS Containment Module Level 2）。
///
/// 大小写不敏感（与 `parse_visibility` 同色，实际匹配走 `to_ascii_lowercase`）。
pub fn parse_content_visibility(value: &str) -> Option<ContentVisibilityValue> {
    match value.trim().to_ascii_lowercase().as_str() {
        "visible" => Some(ContentVisibilityValue::Visible),
        "hidden" => Some(ContentVisibilityValue::Hidden),
        "auto" => Some(ContentVisibilityValue::Auto),
        _ => None,
    }
}

/// 解析 CSS word-break 属性值。
pub fn parse_word_break(value: &str) -> Option<WordBreakValue> {
    match value.trim().to_ascii_lowercase().as_str() {
        "normal" => Some(WordBreakValue::Normal),
        "break-all" => Some(WordBreakValue::BreakAll),
        "keep-all" => Some(WordBreakValue::KeepAll),
        "break-word" => Some(WordBreakValue::BreakWord),
        _ => None,
    }
}

/// 解析 CSS line-break 属性值（CSS Text 3 §5.3）。
pub fn parse_line_break(value: &str) -> Option<LineBreakValue> {
    match value.trim().to_ascii_lowercase().as_str() {
        "auto" => Some(LineBreakValue::Auto),
        "loose" => Some(LineBreakValue::Loose),
        "normal" => Some(LineBreakValue::Normal),
        "strict" => Some(LineBreakValue::Strict),
        "anywhere" => Some(LineBreakValue::Anywhere),
        _ => None,
    }
}

/// 解析 CSS writing-mode 属性值。
pub fn parse_writing_mode(value: &str) -> Option<WritingModeValue> {
    match value.trim().to_ascii_lowercase().as_str() {
        "horizontal-tb" => Some(WritingModeValue::HorizontalTb),
        "vertical-rl" => Some(WritingModeValue::VerticalRl),
        "vertical-lr" => Some(WritingModeValue::VerticalLr),
        // R1785：sideways-rl/lr 的 block-flow 方向等价 vertical-rl/lr（仅 glyph rotation 不同），
        // 在 parse 时规范化为对应 vertical 值——使 sideways 走已验证的 vertical 块流路径
        //（解 block-flow-direction-slr/srl 86% diff）。字形旋转（line-box-direction）是
        // paint-side 独立关注，未实现，留 future。
        "sideways-rl" => Some(WritingModeValue::VerticalRl),
        "sideways-lr" => Some(WritingModeValue::VerticalLr),
        _ => None,
    }
}

/// 解析 CSS text-decoration-line 值。
pub fn parse_text_decoration_line(value: &str) -> Option<TextDecorationLineValue> {
    match value.to_ascii_lowercase().as_str() {
        "none" => Some(TextDecorationLineValue::None),
        "underline" => Some(TextDecorationLineValue::Underline),
        "overline" => Some(TextDecorationLineValue::Overline),
        "line-through" => Some(TextDecorationLineValue::LineThrough),
        "blink" => Some(TextDecorationLineValue::Blink),
        _ => None,
    }
}

/// 解析 CSS text-decoration-style 值。
pub fn parse_text_decoration_style(value: &str) -> Option<TextDecorationStyleValue> {
    match value.to_ascii_lowercase().as_str() {
        "solid" => Some(TextDecorationStyleValue::Solid),
        "double" => Some(TextDecorationStyleValue::Double),
        "dotted" => Some(TextDecorationStyleValue::Dotted),
        "dashed" => Some(TextDecorationStyleValue::Dashed),
        "wavy" => Some(TextDecorationStyleValue::Wavy),
        _ => None,
    }
}

/// 解析 CSS text-decoration-thickness 值（CSS Text Decoration 4 §2.3）。R1402。
///
/// 支持 `auto` / `from-font` 关键字与 `<length-percentage [0,∞]>`。
pub fn parse_text_decoration_thickness(value: &str) -> Option<TextDecorationThicknessValue> {
    let v = value.trim();
    match v.to_ascii_lowercase().as_str() {
        "auto" => Some(TextDecorationThicknessValue::Auto),
        "from-font" => Some(TextDecorationThicknessValue::FromFont),
        _ => {
            let length =
                parse_length(v).or_else(|| parse_math_function(v).map(|expr| LengthValue::Calc(Box::new(expr))))?;
            text_decoration_thickness_length_is_valid(v, &length)
                .then_some(TextDecorationThicknessValue::Length(length))
        }
    }
}

fn text_decoration_thickness_length_is_valid(raw: &str, value: &LengthValue) -> bool {
    if matches!(
        raw.trim().to_ascii_lowercase().as_str(),
        "thin" | "medium" | "thick" | "auto" | "min-content" | "max-content" | "fit-content"
    ) {
        return false;
    }
    match value {
        LengthValue::Px(v)
        | LengthValue::Em(v)
        | LengthValue::Ex(v)
        | LengthValue::Rex(v)
        | LengthValue::Cap(v)
        | LengthValue::Rcap(v)
        | LengthValue::Rem(v)
        | LengthValue::Vh(v)
        | LengthValue::Vw(v)
        | LengthValue::Vmin(v)
        | LengthValue::Vmax(v)
        | LengthValue::Ch(v)
        | LengthValue::Rch(v)
        | LengthValue::Ic(v)
        | LengthValue::Ric(v)
        | LengthValue::Percentage(v) => v.is_finite() && *v >= 0.0,
        LengthValue::Calc(_) => true,
        _ => false,
    }
}

/// 解析 CSS text-decoration-inset 值（CSS Text Decoration 4 §2.4）。R1607。
///
/// 语法：`<length>{1,2}`。1 个值 → start=end；2 个值 → (start, end)。
/// 仅接受真 `<length>`（px/em/rem/ch/v*/%），拒绝 auto/min-content/max-content
/// 等关键字（inset 无关键字值）。负值=向外延伸。
pub fn parse_text_decoration_inset(value: &str) -> Option<TextDecorationInsetValue> {
    // 仅认数值长度，过滤 auto/min-content/max-content 等关键字变体。
    let parse_one = |s: &str| -> Option<LengthValue> {
        let length = parse_length(s)?;
        text_decoration_inset_length_is_valid(s, &length).then_some(length)
    };
    let parts: Vec<&str> = value.split_ascii_whitespace().collect();
    match parts.len() {
        1 => {
            let v = parse_one(parts[0])?;
            Some(TextDecorationInsetValue {
                start: v.clone(),
                end: v,
            })
        }
        2 => Some(TextDecorationInsetValue {
            start: parse_one(parts[0])?,
            end: parse_one(parts[1])?,
        }),
        _ => None,
    }
}

fn text_decoration_inset_length_is_valid(raw: &str, value: &LengthValue) -> bool {
    if matches!(
        raw.trim().to_ascii_lowercase().as_str(),
        "thin" | "medium" | "thick" | "auto" | "min-content" | "max-content" | "fit-content"
    ) {
        return false;
    }
    match value {
        LengthValue::Px(v)
        | LengthValue::Em(v)
        | LengthValue::Ex(v)
        | LengthValue::Rex(v)
        | LengthValue::Cap(v)
        | LengthValue::Rcap(v)
        | LengthValue::Rem(v)
        | LengthValue::Vh(v)
        | LengthValue::Vw(v)
        | LengthValue::Vmin(v)
        | LengthValue::Vmax(v)
        | LengthValue::Ch(v)
        | LengthValue::Rch(v)
        | LengthValue::Ic(v)
        | LengthValue::Ric(v)
        | LengthValue::Percentage(v) => v.is_finite(),
        LengthValue::Calc(_) => true,
        _ => false,
    }
}

/// 解析 CSS text-underline-offset 值（CSS Text Decoration 4 §2.5）。
///
/// 支持 `auto` 与 `<length-percentage>`（如 `11px` / `0.5em` / `50%`）。负值=上抬。
/// 仅认数值长度/百分比，拒绝非法关键字（from-font 等非该属性合法值）。
pub fn parse_text_underline_offset(value: &str) -> Option<TextUnderlineOffsetValue> {
    let v = value.trim();
    if v.eq_ignore_ascii_case("auto") {
        return Some(TextUnderlineOffsetValue::Auto);
    }
    let length = parse_length(v)?;
    text_underline_offset_length_is_valid(v, &length).then_some(TextUnderlineOffsetValue::Length(length))
}

/// 解析 text-decoration-skip-spaces（CSS Text Decoration 4）。R5204。
///
/// `none | all | [ start || end ]`——start/end 可任意序组合（`||` 语法），
/// 其余值非法返回 None（声明被丢弃，回退 initial none）。
pub fn parse_text_decoration_skip_spaces(value: &str) -> Option<TextDecorationSkipSpacesValue> {
    match value.trim().to_ascii_lowercase().as_str() {
        "none" => Some(TextDecorationSkipSpacesValue::None),
        "all" => Some(TextDecorationSkipSpacesValue::All),
        "start" => Some(TextDecorationSkipSpacesValue::StartEnd {
            start: true,
            end: false,
        }),
        "end" => Some(TextDecorationSkipSpacesValue::StartEnd {
            start: false,
            end: true,
        }),
        "start end" | "end start" => Some(TextDecorationSkipSpacesValue::StartEnd { start: true, end: true }),
        _ => None,
    }
}

fn text_underline_offset_length_is_valid(raw: &str, value: &LengthValue) -> bool {
    if matches!(
        raw.trim().to_ascii_lowercase().as_str(),
        "thin" | "medium" | "thick" | "auto" | "min-content" | "max-content" | "fit-content"
    ) {
        return false;
    }
    match value {
        LengthValue::Px(v)
        | LengthValue::Em(v)
        | LengthValue::Ex(v)
        | LengthValue::Rex(v)
        | LengthValue::Cap(v)
        | LengthValue::Rcap(v)
        | LengthValue::Rem(v)
        | LengthValue::Vh(v)
        | LengthValue::Vw(v)
        | LengthValue::Vmin(v)
        | LengthValue::Vmax(v)
        | LengthValue::Ch(v)
        | LengthValue::Rch(v)
        | LengthValue::Ic(v)
        | LengthValue::Ric(v)
        | LengthValue::Percentage(v) => v.is_finite(),
        LengthValue::Calc(_) => true,
        _ => false,
    }
}

/// 解析 CSS text-emphasis-style 值（CSS Text Decoration 3 §3.1）。
/// `none` | [ [ filled | open ] || [ dot | circle | double-circle | triangle | sesame ] ] | <string>
/// 关键字组合解析为对应标记字符（filled dot → '•' 等）；<string> 取首字符。
pub fn parse_text_emphasis_style(value: &str) -> Option<TextEmphasisStyleValue> {
    let v = value.trim();
    if v.eq_ignore_ascii_case("none") {
        return Some(TextEmphasisStyleValue::None);
    }
    // <string>："..." 取首字符
    if v.len() >= 3 && v.starts_with('"') && v.ends_with('"') {
        let inner = &v[1..v.len() - 1];
        return Some(TextEmphasisStyleValue::Char(inner.chars().next().unwrap_or('\u{2022}')));
    }
    // 关键字：[filled|open] [shape] 任意顺序，各可缺省（filled 默认 dot，shape 缺省 filled）
    let mut filled: Option<bool> = None;
    let mut shape: Option<&str> = None;
    for tok in v.split_whitespace() {
        match tok.to_ascii_lowercase().as_str() {
            "filled" if filled.is_none() => filled = Some(true),
            "open" if filled.is_none() => filled = Some(false),
            "dot" | "circle" | "double-circle" | "triangle" | "sesame" if shape.is_none() => {
                shape = Some(match tok {
                    "dot" => "dot",
                    "circle" => "circle",
                    "double-circle" => "double-circle",
                    "triangle" => "triangle",
                    _ => "sesame",
                })
            }
            _ => return None,
        }
    }
    let filled = filled.unwrap_or(true);
    let shape = shape.unwrap_or("dot");
    let ch = match (filled, shape) {
        (true, "dot") => '\u{2022}',            // •
        (false, "dot") => '\u{25E6}',           // ◦
        (true, "circle") => '\u{25CF}',         // ●
        (false, "circle") => '\u{25CB}',        // ○
        (true, "double-circle") => '\u{25C9}',  // ◉
        (false, "double-circle") => '\u{25CE}', // ◎
        (true, "triangle") => '\u{25B2}',       // ▲
        (false, "triangle") => '\u{25B3}',      // △
        (true, "sesame") => '\u{FE45}',         // ﹅
        (false, "sesame") => '\u{FE46}',        // ﹆
        _ => '\u{2022}',
    };
    Some(TextEmphasisStyleValue::Char(ch))
}

/// 解析 CSS text-emphasis-position 值（CSS Text Decoration 3 §3.2）。
/// `[ over | under ] && [ right | left ]`，各可缺省（默认 over right）。
/// 解析 CSS ruby-position 值（CSS Ruby 1 §ruby-position）。
/// over/right（水平同义）→ Over；under → Under；inter-character → InterCharacter
///（当前按 over 近似消费）。
pub fn parse_ruby_position(value: &str) -> Option<RubyPositionValue> {
    match value.trim().to_ascii_lowercase().as_str() {
        "over" | "right" => Some(RubyPositionValue::Over),
        "under" => Some(RubyPositionValue::Under),
        "inter-character" => Some(RubyPositionValue::InterCharacter),
        _ => None,
    }
}

/// 解析 CSS text-emphasis-position 值（CSS Text Decoration 3 §3.2）。
pub fn parse_text_emphasis_position(value: &str) -> Option<TextEmphasisPositionValue> {
    let mut over: Option<bool> = None;
    let mut right: Option<bool> = None;
    let tokens: Vec<&str> = value.split_whitespace().collect();
    if tokens.is_empty() {
        return None;
    }
    for tok in tokens {
        match tok.to_ascii_lowercase().as_str() {
            "over" if over.is_none() => over = Some(true),
            "under" if over.is_none() => over = Some(false),
            "right" if right.is_none() => right = Some(true),
            "left" if right.is_none() => right = Some(false),
            _ => return None,
        }
    }
    let over = over.unwrap_or(true);
    use TextEmphasisPositionValue::*;
    Some(match (over, right) {
        (true, Some(false)) => OverLeft,
        (true, _) => OverRight,
        (false, Some(false)) => UnderLeft,
        (false, _) => UnderRight,
    })
}

/// 解析 CSS text-transform 值。
pub fn parse_text_transform(value: &str) -> Option<TextTransformValue> {
    match value.to_ascii_lowercase().as_str() {
        "none" => Some(TextTransformValue::None),
        "uppercase" => Some(TextTransformValue::Uppercase),
        "lowercase" => Some(TextTransformValue::Lowercase),
        "capitalize" => Some(TextTransformValue::Capitalize),
        _ => None,
    }
}

/// 解析 CSS text-indent 属性值。
///
/// 支持长度值（如 `2em`、`20px`）和百分比值（如 `10%`）。
/// 不支持 `auto` 关键字。
pub fn parse_text_indent(value: &str) -> Option<LengthValue> {
    let v = value.trim();
    if v.eq_ignore_ascii_case("auto") {
        return None;
    }
    let length = parse_length(v)?;
    text_indent_length_is_valid(v, &length).then_some(length)
}

fn text_indent_length_is_valid(raw: &str, value: &LengthValue) -> bool {
    if matches!(
        raw.trim().to_ascii_lowercase().as_str(),
        "thin" | "medium" | "thick" | "auto" | "min-content" | "max-content" | "fit-content"
    ) {
        return false;
    }
    match value {
        LengthValue::Px(v)
        | LengthValue::Em(v)
        | LengthValue::Ex(v)
        | LengthValue::Rex(v)
        | LengthValue::Cap(v)
        | LengthValue::Rcap(v)
        | LengthValue::Rem(v)
        | LengthValue::Vh(v)
        | LengthValue::Vw(v)
        | LengthValue::Vmin(v)
        | LengthValue::Vmax(v)
        | LengthValue::Ch(v)
        | LengthValue::Rch(v)
        | LengthValue::Ic(v)
        | LengthValue::Ric(v)
        | LengthValue::Percentage(v) => v.is_finite(),
        _ => false,
    }
}

/// 解析 CSS letter-spacing / word-spacing 值。
/// "normal" 映射为 LengthValue::Px(0.0)。
pub fn parse_spacing(value: &str) -> Option<LengthValue> {
    let v = value.trim();
    if v.eq_ignore_ascii_case("normal") {
        return Some(LengthValue::Px(0.0));
    }
    parse_length(v)
}

/// 解析 CSS font-weight 属性值。
pub fn parse_font_weight(value: &str) -> Option<FontWeightValue> {
    match value.trim().to_ascii_lowercase().as_str() {
        "bold" => Some(FontWeightValue::Bold),
        "normal" => Some(FontWeightValue::Normal),
        "bolder" => Some(FontWeightValue::Bolder),
        "lighter" => Some(FontWeightValue::Lighter),
        s => {
            // css-fonts-4 §font-weight-numeric：<number [1,1000]>（连续 number，
            // 非 100 倍数合法——font-weight-valid 语料 `1`/`1000`/`101`/`150.25`
            // 驱动；math 函数形走 apply 层 eval 接入，此为字面 number 面）。
            // 存储为 u16 round；非整数串化保真挂账（Absolute(u16) 既有结构）。
            let w: f64 = s.parse().ok()?;
            if w.is_finite() && (1.0..=1000.0).contains(&w) {
                Some(FontWeightValue::Absolute(w.round() as u16))
            } else {
                None
            }
        }
    }
}

/// 解析 CSS font-style 属性值。
pub fn parse_font_style(value: &str) -> Option<FontStyleValue> {
    // CSS 关键字大小写不敏感（NORMAL/Italic/OBLIQUE ≡ normal/italic/oblique）。归一化小写后匹配。
    let value = value.trim().to_ascii_lowercase();
    if value == "normal" {
        Some(FontStyleValue::Normal)
    } else if value == "italic" {
        Some(FontStyleValue::Italic)
    } else if starts_with_oblique_token(&value) {
        let angle_str = value.strip_prefix("oblique")?.trim();
        if angle_str.is_empty() {
            Some(FontStyleValue::Oblique(None))
        } else {
            // 处理 "(angle)" 或 "(angledeg)" 形式
            let angle_str = angle_str
                .strip_prefix('(')
                .unwrap_or(angle_str)
                .strip_suffix(')')
                .unwrap_or(angle_str);
            let angle: f64 = angle_str.trim_end_matches("deg").trim().parse().ok()?;
            if !(-90.0..=90.0).contains(&angle) {
                // css-fonts-4 §font-style-prop：oblique 角度须在 -90deg..=90deg 区间。
                return None;
            }
            // https://drafts.csswg.org/css-values-4/#angles
            angle.is_finite().then_some(FontStyleValue::Oblique(Some(angle)))
        }
    } else {
        None
    }
}

fn starts_with_oblique_token(value: &str) -> bool {
    let Some(rest) = value.strip_prefix("oblique") else {
        return false;
    };
    rest.is_empty() || rest.starts_with(char::is_whitespace) || rest.starts_with('(')
}

/// k238 display canonical/文法钉测（WPT css-display/parsing oracle 硬锚）。
#[cfg(test)]
mod k238_display_canonical_tests {
    use crate::values::parse_display_canonical;

    #[test]
    fn canonical_table_wpt_oracle() {
        // display-valid.html serialization 硬锚（canonical 等价短形全表）
        const T: &[(&str, &str)] = &[
            ("flow", "block"),
            ("flow list-item", "list-item"),
            ("list-item flow", "list-item"),
            ("flow-root list-item", "flow-root list-item"),
            ("list-item flow-root", "flow-root list-item"),
            ("block flow", "block"),
            ("flow block", "block"),
            ("flow-root block", "flow-root"),
            ("block flow-root", "flow-root"),
            ("flex block", "flex"),
            ("block flex", "flex"),
            ("grid block", "grid"),
            ("block grid", "grid"),
            ("table block", "table"),
            ("block table", "table"),
            ("block ruby", "block ruby"),
            ("ruby block", "block ruby"),
            ("block list-item", "list-item"),
            ("list-item block", "list-item"),
            ("flow block list-item", "list-item"),
            ("block flow list-item", "list-item"),
            ("flow list-item block", "list-item"),
            ("block list-item flow", "list-item"),
            ("list-item block flow", "list-item"),
            ("list-item flow block", "list-item"),
            ("flow-root block list-item", "flow-root list-item"),
            ("block flow-root list-item", "flow-root list-item"),
            ("flow-root list-item block", "flow-root list-item"),
            ("block list-item flow-root", "flow-root list-item"),
            ("list-item block flow-root", "flow-root list-item"),
            ("list-item flow-root block", "flow-root list-item"),
            ("inline flow", "inline"),
            ("flow inline", "inline"),
            ("flow-root inline", "inline-block"),
            ("inline flow-root", "inline-block"),
            ("flex inline", "inline-flex"),
            ("inline flex", "inline-flex"),
            ("grid inline", "inline-grid"),
            ("inline grid", "inline-grid"),
            ("table inline", "inline-table"),
            ("inline table", "inline-table"),
            ("inline ruby", "ruby"),
            ("ruby inline", "ruby"),
            ("inline list-item", "inline list-item"),
            ("list-item inline", "inline list-item"),
            ("flow inline list-item", "inline list-item"),
            ("inline flow list-item", "inline list-item"),
            ("flow list-item inline", "inline list-item"),
            ("inline list-item flow", "inline list-item"),
            ("list-item inline flow", "inline list-item"),
            ("list-item flow inline", "inline list-item"),
            ("flow-root inline list-item", "inline flow-root list-item"),
            ("inline flow-root list-item", "inline flow-root list-item"),
            ("flow-root list-item inline", "inline flow-root list-item"),
            ("inline list-item flow-root", "inline flow-root list-item"),
            ("list-item inline flow-root", "inline flow-root list-item"),
            ("list-item flow-root inline", "inline flow-root list-item"),
            ("run-in flow", "run-in"),
            ("flow run-in", "run-in"),
            ("flow-root run-in", "run-in flow-root"),
            ("run-in flow-root", "run-in flow-root"),
            ("flex run-in", "run-in flex"),
            ("run-in flex", "run-in flex"),
            ("grid run-in", "run-in grid"),
            ("run-in grid", "run-in grid"),
            ("table run-in", "run-in table"),
            ("run-in table", "run-in table"),
            ("run-in ruby", "run-in ruby"),
            ("ruby run-in", "run-in ruby"),
            ("run-in list-item", "run-in list-item"),
            ("list-item run-in", "run-in list-item"),
            ("flow run-in list-item", "run-in list-item"),
            ("run-in flow list-item", "run-in list-item"),
            ("flow list-item run-in", "run-in list-item"),
            ("run-in list-item flow", "run-in list-item"),
            ("list-item run-in flow", "run-in list-item"),
            ("list-item flow run-in", "run-in list-item"),
            ("flow-root run-in list-item", "run-in flow-root list-item"),
            ("run-in flow-root list-item", "run-in flow-root list-item"),
            ("flow-root list-item run-in", "run-in flow-root list-item"),
            ("run-in list-item flow-root", "run-in flow-root list-item"),
            ("list-item run-in flow-root", "run-in flow-root list-item"),
            ("list-item flow-root run-in", "run-in flow-root list-item"),
        ];
        for (i, o) in T {
            assert_eq!(
                parse_display_canonical(i).map(|(s, _)| s).as_deref(),
                Some(*o),
                "input={}",
                i
            );
        }
    }

    #[test]
    fn invalid_table_wpt_oracle() {
        // display-invalid.html 55 形全拒（独占类组合/槽位重复/list-item 域门外）
        const T: &[&str] = &[
            "grid inline-grid",
            "none grid",
            "none flow",
            "none ruby",
            "none flow-root",
            "none list-item",
            "contents list-item",
            "list-item contents",
            "flow flow",
            "block block",
            "flow flow-root",
            "flow-root flow-root",
            "block inline",
            "flex ruby",
            "ruby flex",
            "inline inline",
            "flex flex",
            "grid flex",
            "ruby grid",
            "flex grid",
            "grid table",
            "table flex",
            "flex table",
            "ruby table",
            "table table",
            "table flow-root",
            "flow-root ruby",
            "list-item list-item",
            "list-item table",
            "flex list-item",
            "list-item grid",
            "flow flow list-item",
            "grid flow list-item",
            "flow list-item flow",
            "block list-item block",
            "list-item flow-root flow",
            "list-item block block",
            "list-item block list-item",
            "list-item flow-root list-item",
            "list-item flow-root block list-item",
            "list-item block flow-root list-item",
            "block list-item flow-root list-item",
            "flow-root list-item block list-item",
            "list-item ruby",
            "ruby list-item",
            "ruby ruby",
            "ruby flow",
            "flow ruby",
            "ruby flow-root",
            "grid ruby",
            "table ruby",
            "table-row flow",
            "flow table-row",
            "table-row-group flow-root",
            "flex table-row-group",
        ];
        for i in T {
            assert_eq!(parse_display_canonical(i), None, "input={}", i);
        }
    }
    #[test]
    fn layout_fallback_and_single_word_domain() {
        use super::super::DisplayValue;
        // 单词直映（串无空格不走 Canonical 捕获）
        for (i, s) in [
            ("block", "block"),
            ("inline", "inline"),
            ("flow", "block"), // 单 inside 值等价短形折叠
            ("flow-root", "flow-root"),
            ("list-item", "list-item"),
            ("ruby", "ruby"),
            ("none", "none"),
            ("contents", "contents"),
            ("run-in", "run-in"),
            ("table-row-group", "table-row-group"),
            ("ruby-base", "ruby-base"),
        ] {
            let (got, v) = parse_display_canonical(i).expect(i);
            assert_eq!(got, s, "input={i}");
            assert_ne!(v, DisplayValue::Canonical("x".into()), "single word {i}");
        }
        // 组合捕获域＋layout_fallback 降级（串保真↔布局近似双轨）
        let (s, v) = parse_display_canonical("flow-root list-item").expect("fl li");
        assert_eq!(s, "flow-root list-item");
        assert_eq!(v.layout_fallback(), DisplayValue::ListItem);
        let (_, v) = parse_display_canonical("run-in flex").expect("ri flex");
        assert_eq!(v.layout_fallback(), DisplayValue::RunIn);
        let (_, v) = parse_display_canonical("block ruby").expect("block ruby");
        assert_eq!(v.layout_fallback(), DisplayValue::Block);
        // CSS-wide keyword 归调用方（回调/shim 层收口，此处不受理）
        assert_eq!(parse_display_canonical("inherit"), None);
    }
}

/// 刀k379 display grid-lanes 钉测（wptfyi-css，2026-12-14）：css-grid-3 lanes
/// 容器 display 值进入 `||` 组合文法（inside 槽 6），枚举近似 Grid（taffy 无
/// masonry/lane 打包布局，轨道计算复用既有 Display::Grid 全链——converter/
/// 树构建/gCS resolved track 通道；串层保 grid-lanes/inline-grid-lanes 原词）。
/// https://drafts.csswg.org/css-grid-3/#grid-lanes-containers
#[cfg(test)]
mod k379_display_grid_lanes_tests {
    use super::super::{DisplayValue, parse_display_canonical};

    #[test]
    fn single_word_forms_map_grid_with_string_fidelity() {
        // 单词形：枚举直映 Grid（非 Canonical 捕获——布局门以枚举 Grid 判定），
        // canonical 串保原词。
        assert_eq!(
            parse_display_canonical("grid-lanes"),
            Some(("grid-lanes".to_string(), DisplayValue::Grid))
        );
        assert_eq!(
            parse_display_canonical("inline-grid-lanes"),
            Some(("inline-grid-lanes".to_string(), DisplayValue::Grid))
        );
    }

    #[test]
    fn combo_forms_fold_canonical_short_form() {
        // `||` 组合：outside 缺省 block 折叠（`block grid-lanes`→`grid-lanes`）、
        // inline 组合两词保留（`inline grid-lanes` 无 legacy 短形注册，k383⑭
        // 修正——WPT tentative display-computed/display-valid 期望回读两词原形）、
        // 顺序无关（css-display-3 `||` 组合文法）。
        assert_eq!(
            parse_display_canonical("block grid-lanes"),
            Some(("grid-lanes".to_string(), DisplayValue::Grid))
        );
        assert_eq!(
            parse_display_canonical("grid-lanes block"),
            Some(("grid-lanes".to_string(), DisplayValue::Grid))
        );
        assert_eq!(
            parse_display_canonical("inline grid-lanes"),
            Some(("inline grid-lanes".to_string(), DisplayValue::Grid))
        );
        assert_eq!(
            parse_display_canonical("grid-lanes inline"),
            Some(("inline grid-lanes".to_string(), DisplayValue::Grid))
        );
    }

    #[test]
    fn run_in_combo_no_array_bound_panic() {
        // run-in 组合 wildcard 臂词表扩 inside=6：防数组越界 panic（不扩表
        // `run-in grid-lanes` 直接 index out of bounds）；两词形照既有组合捕获
        // 约定收 Canonical（`run-in flex` 同款），layout_fallback 沿 run-in 降级。
        let (s, v) = parse_display_canonical("run-in grid-lanes").expect("ri lanes");
        assert_eq!(s, "run-in grid-lanes");
        assert_eq!(v, DisplayValue::Canonical("run-in grid-lanes".into()));
        assert_eq!(v.layout_fallback(), DisplayValue::RunIn);
    }

    #[test]
    fn slot_duplicate_and_listitem_domain_rejected() {
        // inside 槽位重复恒拒（css-display-3 槽位文法）；list-item 域门扩
        // grid-lanes（css-grid-3 lanes 容器非 list-item 可配 inside 型）。
        assert_eq!(parse_display_canonical("grid grid-lanes"), None);
        assert_eq!(parse_display_canonical("grid-lanes flex"), None);
        assert_eq!(parse_display_canonical("list-item grid-lanes"), None);
        assert_eq!(parse_display_canonical("grid-lanes list-item"), None);
    }
}

/// 刀k383⑭ blockification 等价表钉测（wptfyi-css，2026-12-16）：css-display-3
/// §2.7 / CSS2 §9.7 单源表 `DisplayValue::blockified`。表域以 WPT
/// css-display/parsing/display-computed `test_display_affected` displayValues
/// 列表为锚（internal 7 型＋caption、ruby-base/ruby-text → block；inline 系按
/// legacy 短形；list-item/contents 不变）。
#[cfg(test)]
mod k38314_blockified_tests {
    use super::super::DisplayValue;

    #[test]
    fn internal_and_inline_forms_blockify() {
        // CSS2 §9.7 internal 表（WPT 列表：table-internal×7＋caption→block）。
        for v in [
            DisplayValue::TableRowGroup,
            DisplayValue::TableHeaderGroup,
            DisplayValue::TableFooterGroup,
            DisplayValue::TableRow,
            DisplayValue::TableColumn,
            DisplayValue::TableColumnGroup,
            DisplayValue::TableCell,
            DisplayValue::TableCaption,
            DisplayValue::Inline,
            DisplayValue::InlineBlock,
        ] {
            assert_eq!(v.blockified(), DisplayValue::Block, "{v:?} 应块化为 block");
        }
        // legacy 短形块化：inline-table→table、inline-flex→flex、inline-grid→grid。
        assert_eq!(DisplayValue::InlineTable.blockified(), DisplayValue::Table);
        assert_eq!(DisplayValue::InlineFlex.blockified(), DisplayValue::Flex);
        assert_eq!(DisplayValue::InlineGrid.blockified(), DisplayValue::Grid);
    }

    #[test]
    fn ruby_internal_and_invariants() {
        // ruby 系 internal（canonical 捕获形）→ block；ruby 本体、组合形不变。
        assert_eq!(
            DisplayValue::Canonical("ruby-base".into()).blockified(),
            DisplayValue::Block
        );
        assert_eq!(
            DisplayValue::Canonical("ruby-text".into()).blockified(),
            DisplayValue::Block
        );
        assert_eq!(
            DisplayValue::Canonical("ruby".into()).blockified(),
            DisplayValue::Canonical("ruby".into())
        );
        assert_eq!(
            DisplayValue::Canonical("block ruby".into()).blockified(),
            DisplayValue::Canonical("block ruby".into())
        );
        // 不变域：list-item / contents / none / 块级原样。
        assert_eq!(DisplayValue::ListItem.blockified(), DisplayValue::ListItem);
        assert_eq!(DisplayValue::Contents.blockified(), DisplayValue::Contents);
        assert_eq!(DisplayValue::None.blockified(), DisplayValue::None);
        assert_eq!(DisplayValue::Block.blockified(), DisplayValue::Block);
        assert_eq!(DisplayValue::Table.blockified(), DisplayValue::Table);
        assert_eq!(DisplayValue::Grid.blockified(), DisplayValue::Grid);
    }
}
