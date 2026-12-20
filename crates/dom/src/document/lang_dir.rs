//! Document 语言与方向性伪类判定 —— 拆自 `mod.rs`（rule 5 单文件 <2000 行，R3281）。
//!
//! 本模块为 [`super::Document`] 的语言/方向面（`:lang()`/`:dir()`/`:scope` 的权威判定）。
//! R3281 为闭合 DOM 选择器与 style-system CSS 的一致性，把这三类伪类的逻辑从 style-system
//! matcher（私有 `lang_range_matches`/`element_is_rtl`/`auto_is_rtl`/`auto_first_strong`/
//! `is_strong_rtl`/`is_strong_ltr`）提升为 Document 权威方法（DOM `query.rs`
//! `element_matches_selector` 与 style-system matcher 共享之，删去 style-system 重复 helper）。
//!
//! 作为 `document` 模块的**子模块**，可访问 [`super::Document`] 的私有字段（`nodes`）与
//! `mod.rs` 的私有查询助手（`parent_element_node` 等）——Rust 隐私规则：私有项对定义模块及
//! 其后代可见，故无需任何可见性改动（行为不变重组，镜像 R3280 `form_state.rs`、R3164 `shadow.rs`
//! 拆分模式）。

use crate::node::{NodeId, NodeKind};

use super::Document;

impl Document {
    /// `:scope` 的权威判定（CSS Selectors L4 §8）。
    ///
    /// 文档样式表中等价 `:root`（匹配文档根元素 `<html>`）。本引擎 DOM 选择器路径镜像 style-system
    /// 语义：`:scope` 命中文档根元素。注：querySelector 的「调用元素即 scope」语义（如
    /// `el.querySelectorAll(":scope > div")`）需把 scope NodeId 贯穿 matches 链，为 follow-up。
    ///
    /// 供 DOM `:scope` 选择器（`element_matches_selector`）与 style-system `:scope` CSS 匹配共享。
    pub fn is_scope_element(&self, node: NodeId) -> bool {
        // 文档根元素 = 无元素父的元素（`<html>`），与 `compute_element_position` 的 is_root 同义。
        self.nodes
            .get(node)
            .is_some_and(|n| matches!(n.kind, NodeKind::Element(_)))
            && self.parent_element_node(node).is_none()
    }

    /// `:lang(ranges)` 的权威匹配（CSS Selectors L4 §14）。
    ///
    /// 元素语言 = 自身或最近祖先的语言属性（向上查找首个，属性读取规则见
    /// [`Self::element_language`]——刀k448 按文档形态分流：HTML 形态 per-node ns
    /// 规则 HTML ns 元素仅 `lang`、外来元素仅 `xml:lang`；XML 形态 `xml:lang`
    /// 优先全 ns）；元素语言匹配
    /// **任一**语言范围即命中（逗号列表 OR）。范围大小写不敏感；`*` 为 BCP 47 通配符。
    /// 须祖先链求值（故 [`crate::query`] `matches_full` 延后返 true，由本方法复评）。
    ///
    /// 祖先链（含根元素）全无 lang 时按 spec「language of a node」Otherwise 分支回落
    /// pragma-set default language（`<meta http-equiv=content-language>`，见
    /// [`Self::pragma_set_default_language`]；https://html.spec.whatwg.org/multipage/dom.html#language）。
    /// 空 `lang=""` = explicitly unknown，立即 false 不再回落（spec 同段）。HTTP
    /// Content-Language 头回落本层不可达（快照无网络头域）——harness 层等价面由
    /// runner `.headers` sidecar → meta pragma 转注入承担（刀k448
    /// `inject_content_language_sidecar_meta`，pragma 通道本层已实现）；真响应头
    /// 域快照通道仍 FIXME 暂缺。
    ///
    /// 供 DOM `:lang()` 选择器（`element_matches_selector`）与 style-system `:lang()` CSS 匹配共享，
    /// 保证选择器与样式一致。
    pub fn matches_lang(&self, node: NodeId, ranges: &[String]) -> bool {
        let mut current = Some(node);
        while let Some(n) = current {
            if let Some(lang) = self.element_language(n) {
                if lang.is_empty() {
                    return false;
                }
                return ranges.iter().any(|r| lang_range_matches(r, &lang));
            }
            current = self.parent_node(n);
        }
        self.pragma_set_default_language()
            .is_some_and(|lang| ranges.iter().any(|r| lang_range_matches(r, &lang)))
    }

    /// 单元素语言属性判定（刀k448），按文档形态分流：
    /// - **HTML 文档形态**（默认）：per-node ns 规则——HTML 命名空间元素仅读
    ///   no-namespace `lang`，HTML 文档中 HTML ns 元素的 `xml:lang` 无效果
    ///   （the-lang-attribute-002 钉面：`<html xml:lang=ko>` 不参与 `:lang`）；
    ///   非 HTML 命名空间（SVG/MathML 外来元素）仅读 `xml:lang`（unnamespaced
    ///   `lang` 不参与——lang-attribute.window.js unnamespaced 案钉面）。
    /// - **XML 文档形态**（[`Self::xml_form`]，.xht/.xhtml 语料页）：`xml:lang`
    ///   全 ns 优先、`lang` 回落（XML 规范语言声明面；XHTML reftest
    ///   lang-pseudoclass-002.xht 钉面——XML 文档 HTML ns 元素经 `xml:lang` 参与语言判定）。
    ///
    /// 存储形态双兼容：HTML tokenizer 整名 `xml:lang` local（k402 注记）与真 ns
    /// 解析 prefix+local 皆经 `attr_full_name_eq` 命中。
    /// https://html.spec.whatwg.org/multipage/dom.html#the-lang-and-xml:lang-attributes
    /// FIXME: XML 形态仍经 html5ever HTML tokenizer 解析（ns/DTD 语义缺位），
    /// 旗标是 MIME 形态信号非解析器形态；style-system `effective_lang`（R2856
    /// quotes 面）仍 xml:lang 优先不分流，渲染流领域移交同步。
    fn element_language(&self, id: NodeId) -> Option<String> {
        const HTML_NS: &str = "http://www.w3.org/1999/xhtml";
        let node = self.get(id)?;
        let NodeKind::Element(el) = &node.kind else {
            return None;
        };
        if self.xml_form {
            return self
                .get_attribute(id, "xml:lang")
                .or_else(|| self.get_attribute(id, "lang"));
        }
        if el.namespace() == HTML_NS {
            self.get_attribute(id, "lang")
        } else {
            self.get_attribute(id, "xml:lang")
        }
    }

    /// pragma-set default language（HTML meta「Content language state」pragma，
    /// https://html.spec.whatwg.org/multipage/semantics.html#meta-content-language-state）：
    /// 文档序最后一个通过 pragma 算法的合格 `<meta http-equiv=content-language>` 的候选；
    /// 无合格 meta → None。只走主树子链——template contents / shadow root 在侧表，
    /// 不参与 pragma（spec pragma 处理面向文档树）。
    // OPTIMIZATION: 每次 `:lang()` 无祖先 lang 即全树扫描（O(n)）。`:lang` 选择器罕见且
    // pragma 面冷，缓存须在属性 set/元素插拔全 mutation 路径挂失效，暂不引入。
    fn pragma_set_default_language(&self) -> Option<String> {
        let mut result: Option<String> = None;
        let mut stack = vec![self.root];
        while let Some(id) = stack.pop() {
            if let Some(candidate) = self.meta_content_language_candidate(id) {
                result = Some(candidate); // 文档序遍历，最后一个合格 pragma 胜出
            }
            let mut children = self.child_nodes(id);
            children.reverse(); // stack LIFO → 还原文档序
            stack.extend(children);
        }
        result
    }

    /// 单节点的 Content language state pragma 候选——非 `<meta http-equiv=content-language>`
    /// 或 pragma 算法任一步失效 → None。算法逐行对应 spec 步骤 1-8：
    /// 无 content 属性、http-equiv 非 ASCII 大小写不敏感匹配、content 含逗号、
    /// 跳过 ASCII 空白后无非空 token，均不设默认语言。
    fn meta_content_language_candidate(&self, id: NodeId) -> Option<String> {
        let node = self.get(id)?;
        let NodeKind::Element(el) = &node.kind else {
            return None;
        };
        if !el.local_name().eq_ignore_ascii_case("meta") {
            return None;
        }
        if !self
            .get_attribute(id, "http-equiv")?
            .eq_ignore_ascii_case("content-language")
        {
            return None;
        }
        let content = self.get_attribute(id, "content")?;
        // spec 步骤 2：content 含 U+002C COMMA → pragma 失效。
        if content.contains(',') {
            return None;
        }
        // spec 步骤 5-8：跳过 ASCII 空白收集首个非空白段，空则不设。
        Some(content.split_ascii_whitespace().next()?.to_string())
    }

    /// `:dir(ltr|rtl)` 的权威匹配（CSS Selectors L4 §14）。
    ///
    /// 元素方向性按 HTML §3.2.6.4 the-directionality 算法求值（switch on `dir` 属性态）：
    /// LTR/RTL 态直取；Auto 态走 auto directionality（表单关联元素＝value 面首个强方向
    /// 字符，其余＝子树 contained-text 扫描）；Undefined 态（`dir` 缺省或无效值，二者
    /// default 同为 Undefined 态）＝bdi → contents、`input type=tel` → 恒 LTR（不继承
    /// 父）、其余 → 父方向性继承。`dir` 参数归一化为小写，非 ltr/rtl 不匹配。须祖先链 +
    /// 子树扫描（故 [`crate::query`] `matches_full` 延后返 true，由本方法复评）。
    ///
    /// 注：input/textarea 的 dirty value（IDL `.value` 写）宿主静态面不可见——运行时面由
    /// engine shim `:dir()` 臂覆盖（part01 `_zwK185*` 候选门＋part04 matches／part06 qSA）。
    ///
    /// 供 DOM `:dir()` 选择器（`element_matches_selector`）与 style-system `:dir()` CSS 匹配共享。
    pub fn matches_dir(&self, node: NodeId, dir: &str) -> bool {
        let is_rtl = element_is_rtl(self, node);
        match dir {
            "rtl" => is_rtl,
            "ltr" => !is_rtl,
            // 未知方向值（含空）不匹配任何元素
            _ => false,
        }
    }
}

/// `dir` 属性态（HTML §3.2.6.4 the-dir-attribute，enumerated attribute）：关键字
/// ltr/rtl/auto（ASCII 大小写不敏感）→ 对应态；missing value default 与 invalid value
/// default 皆 Undefined 态。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DirState {
    Ltr,
    Rtl,
    Auto,
    Undefined,
}

/// 读节点 `dir` 属性态（关键字 ASCII 大小写不敏感精确匹配，无 trim）。
fn dir_attribute_state(doc: &Document, node: NodeId) -> DirState {
    match doc.get_attribute(node, "dir") {
        Some(v) => match v.to_ascii_lowercase().as_str() {
            "ltr" => DirState::Ltr,
            "rtl" => DirState::Rtl,
            "auto" => DirState::Auto,
            _ => DirState::Undefined, // invalid value default
        },
        None => DirState::Undefined, // missing value default
    }
}

/// 元素是否为 RTL 方向（HTML §3.2.6.4 the-directionality，switch on `dir` 属性态）。
/// 刀185（wptfyi-html）spec 化重写：Undefined 态 bdi → auto-contents、`input type=tel`
/// → 恒 LTR（不继承父——WPT dir.html input-tel1/2 在 dir=rtl 父内期望 ltr 的断言面）、
/// 其余 → 父方向性；Auto 态表单关联元素（input 文本族/button 族＋textarea）走 value 面
///（非 contents 扫描——ta1-ta3/dir-html-input-dynamic-text 断言面），其余走子树
/// contained-text 扫描（跳过 bdi/script/style/textarea/dir 态非 Undefined 的后代子树）。
/// https://html.spec.whatwg.org/multipage/dom.html#the-directionality
fn element_is_rtl(doc: &Document, node: NodeId) -> bool {
    match dir_attribute_state(doc, node) {
        DirState::Ltr => false,
        DirState::Rtl => true,
        DirState::Auto => auto_directionality_is_rtl(doc, node),
        DirState::Undefined => {
            if element_has_local_name(doc, node, "bdi") {
                return auto_directionality_is_rtl(doc, node);
            }
            if is_input_in_telephone_state(doc, node) {
                return false;
            }
            parent_directionality_is_rtl(doc, node)
        }
    }
}

/// 元素 local name ASCII 大小写不敏感比较（HTML 文档 local name 已小写；防御异大小写形）。
fn element_has_local_name(doc: &Document, node: NodeId, name: &str) -> bool {
    doc.get(node)
        .is_some_and(|n| matches!(&n.kind, NodeKind::Element(el) if el.local_name().eq_ignore_ascii_case(name)))
}

/// `input` 元素 type 属性是否处于 Telephone 态（关键字 tel，ASCII 大小写不敏感；
/// 缺失/无效 → Text 态，非本态）。
fn is_input_in_telephone_state(doc: &Document, node: NodeId) -> bool {
    element_has_local_name(doc, node, "input")
        && doc
            .get_attribute(node, "type")
            .is_some_and(|t| t.eq_ignore_ascii_case("tel"))
}

/// auto-directionality form-associated（HTML §the-directionality）：input 的
/// Hidden/Text/Search/Telephone/URL/Email/Password/Submit Button/Reset Button/Button 态，
/// 与 textarea。input type 缺失/无效 → Text 态（仍在集内）；其余已知态（checkbox/radio/
/// date 族/number/range/color/file/image）不在集。
fn is_auto_directionality_form_associated(doc: &Document, node: NodeId) -> bool {
    if element_has_local_name(doc, node, "textarea") {
        return true;
    }
    if !element_has_local_name(doc, node, "input") {
        return false;
    }
    let ty = doc
        .get_attribute(node, "type")
        .map(|t| t.to_ascii_lowercase())
        .unwrap_or_default();
    !matches!(
        ty.as_str(),
        "checkbox"
            | "radio"
            | "file"
            | "number"
            | "range"
            | "date"
            | "month"
            | "week"
            | "time"
            | "datetime-local"
            | "color"
            | "image"
    )
}

/// Auto 态方向性（HTML §the-directionality「auto directionality」）：表单关联元素走
/// value 面首个强方向字符（input＝value 内容属性——dirty value 静态面不可见，shim
/// 运行时臂覆盖；textarea＝子文本内容，raw value 默认层），其余（slot/shadow 面未支持，
/// FIXME）走子树 contained-text 扫描。无强字符/空值按 spec 落 'ltr'（null 同向合并）。
fn auto_directionality_is_rtl(doc: &Document, node: NodeId) -> bool {
    if is_auto_directionality_form_associated(doc, node) {
        let value = if element_has_local_name(doc, node, "textarea") {
            doc.text_content(node).unwrap_or_default()
        } else {
            doc.get_attribute(node, "value").unwrap_or_default()
        };
        return first_strong_is_rtl(&value);
    }
    contained_text_auto_directionality(doc, node).unwrap_or(false)
}

/// contained text auto directionality（HTML §the-directionality）：前序遍历子树文本，
/// 跳过 bdi/script/style/textarea 或 `dir` 态非 Undefined（含 auto——自身解析不外溢）
/// 的后代子树；首个强方向字符定方向，无 → None。
/// FIXME(slot/shadow)：slot assigned-nodes 分支未支持（引擎无 shadow slot 面）。
/// FIXME(同 turn 写)：读快照文本——同 turn SetText 由 engine shim 运行时臂覆盖。
fn contained_text_auto_directionality(doc: &Document, root: NodeId) -> Option<bool> {
    for &child in &doc.child_nodes(root) {
        if let Some(d) = contained_scan(doc, child) {
            return Some(d);
        }
    }
    None
}

/// contained-text 扫描单节点：元素子先验跳过类（整棵子树剪枝），文本子首个强方向
/// 字符即定；元素子递归（祖先链跳过语义由剪枝承载——被跳过的子树整支不进入）。
fn contained_scan(doc: &Document, node_id: NodeId) -> Option<bool> {
    let node = doc.get(node_id)?;
    match &node.kind {
        NodeKind::Element(_) => {
            if contained_skip_category(doc, node_id) {
                return None;
            }
            for &child in &doc.child_nodes(node_id) {
                if let Some(d) = contained_scan(doc, child) {
                    return Some(d);
                }
            }
            None
        }
        NodeKind::Text(t) => first_strong_direction(&t.content),
        _ => None,
    }
}

/// contained-text 扫描跳过类：bdi/script/style/textarea，或 `dir` 属性态非 Undefined
///（present＋valid——invalid 值落 Undefined 态不跳过）。
fn contained_skip_category(doc: &Document, node: NodeId) -> bool {
    element_has_local_name(doc, node, "bdi")
        || element_has_local_name(doc, node, "script")
        || element_has_local_name(doc, node, "style")
        || element_has_local_name(doc, node, "textarea")
        || dir_attribute_state(doc, node) != DirState::Undefined
}

/// 父方向性（HTML §the-directionality「parent directionality」）：父为元素 → 递归该
/// 元素方向性（含其自身 `dir` 态解析）；非元素父（document/fragment）→ 'ltr'。
/// FIXME(shadow)：shadow root → host 分支未支持。
fn parent_directionality_is_rtl(doc: &Document, node: NodeId) -> bool {
    match doc.parent_element_node(node) {
        Some(p) => element_is_rtl(doc, p),
        None => false,
    }
}

/// 文本首强方向字符（HTML text node directionality；[BIDI] L/AL/R 类近似——强 RTL
/// 脚本区与强 LTR 拉丁/希腊/西里尔区段，见 [`is_strong_rtl`]/[`is_strong_ltr`]）。
fn first_strong_direction(text: &str) -> Option<bool> {
    for ch in text.chars() {
        if is_strong_rtl(ch) {
            return Some(true);
        }
        if is_strong_ltr(ch) {
            return Some(false);
        }
    }
    None
}

/// value 面方向判定：首强字符定方向，无强字符 → 'ltr'（spec「value 非空 → ltr」与
///「空 → null → 调用侧 ltr」同向合并）。
fn first_strong_is_rtl(text: &str) -> bool {
    first_strong_direction(text).unwrap_or(false)
}

/// BCP 47 语言范围匹配（大小写不敏感）。
///
/// 裸 `*` 匹配任意非空语言。否则按子标签（`-` 分隔）位置匹配：范围的每个子标签须与语言对应
/// 子标签相等，`*` 匹配任意单个子标签；范围子标签数 ≤ 语言子标签数（前缀语义，故
/// `:lang(en)` 匹配 `en-US`，而 `:lang(en-US)` 不匹配 `en`）。
fn lang_range_matches(range: &str, lang: &str) -> bool {
    let range = range.to_ascii_lowercase();
    let lang = lang.to_ascii_lowercase();
    if range == "*" {
        return !lang.is_empty();
    }
    let r_tags: Vec<&str> = range.split('-').collect();
    let l_tags: Vec<&str> = lang.split('-').collect();
    if r_tags.len() > l_tags.len() {
        return false;
    }
    r_tags.iter().enumerate().all(|(i, r)| *r == "*" || *r == l_tags[i])
}

/// 强 RTL 字符：希伯来/阿拉伯/叙利亚/塔安那/恩科等 RTL 脚本区（含 presentation forms）。
fn is_strong_rtl(c: char) -> bool {
    matches!(c as u32,
        0x0590..=0x05FF   // Hebrew
        | 0x0600..=0x06FF // Arabic
        | 0x0700..=0x074F // Syriac
        | 0x0780..=0x07BF // Thaana
        | 0x07C0..=0x07FF // NKo
        | 0x0800..=0x083F // Samaritan
        | 0x0840..=0x085F // Mandaic
        | 0xFB1D..=0xFB4F // Hebrew presentation forms
        | 0xFB50..=0xFDFF // Arabic presentation forms-A
        | 0xFE70..=0xFEFF // Arabic presentation forms-B
    )
}

/// 强 LTR 字符：拉丁/希腊/西里尔字母（CJK 等中性字符不算强 LTR，继续扫描）。
fn is_strong_ltr(c: char) -> bool {
    let u = c as u32;
    (0x0041..=0x024F).contains(&u) // Latin + Latin Extended
        || (0x0370..=0x03FF).contains(&u) // Greek
        || (0x0400..=0x04FF).contains(&u) // Cyrillic
}
