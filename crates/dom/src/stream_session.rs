//! k358（wptfyi-dom，2026-12-12）：HTML 片段**流式解析会话**——跨 write 持久的
//! 解析器状态。旧流式写链逐批 `parse_html_fragment*`（每批全新解析＝批界即
//! EOF：跨 chunk 开元素重创建、chunk 界 foster 上下文丢失、文本不合并），
//! stream-fragment-context C1-C6 族 17F 勘根。本模块持 html5ever 驱动
//! `Parser`（tokenizer＋树构建器）跨 feed 存活——chunk 界仅 tokenizer 输入事件，
//! 开元素栈/foster 上下文/文本合并天然跨批（spec 流式方法语义：chunk 边界不
//! 是 EOF）。每 feed 后 [`DomBuilder::stream_ops_json`] 发增量 op 流（创建/文本
//! 增量/pop 清单），消费端 shim 逐 op 物化落位——渐进插入语义保持（已物化节
//! 点不重建，跨批子级按 `p` 锚追加）。close 即 `Parser::finish`（EOF 弹栈——
//! C6 style sheet 门 pop 点）＋终轮增量。
//!
//! 会话树为解析私有 mock 文档（合成 html 根包裹片段节点）；活文档映射只在
//! shim 侧（`fid`→已物化活节点表）。foster 落位由 op `f` 字段（foster 目标
//! fid）携带——shim 按活树当前位次解析插入点（流域逃逸静默丢弃＝k356 同章）。

use crate::document::Document;
use crate::node::{NodeId, NodeKind, QuirksMode, ShadowRootMode, SlotAssignment};
use crate::parser::{DomBuilder, HTML_NAMESPACE};
use hashbrown::HashMap;
use std::collections::HashSet;
use tendril::StrTendril;

/// 流式片段解析会话（跨 write 解析器状态持有者——**不可跨线程**，html5ever
/// Parser 非线程安全；消费端 engine 桥 thread_local 注册表）。
pub struct HtmlStreamSession {
    parser: Option<html5ever::driver::Parser<DomBuilder>>,
    seen: HashSet<NodeId>,
    text_len: HashMap<NodeId, usize>,
    finished: bool,
}

impl HtmlStreamSession {
    /// 创建会话。`ctx_ns`/`ctx_local`＝context 元素（HTML ns 传全名；外来 ns
    /// 传真名——html5ever 集成点判定消费，k278 同章）。`scripting`＝inert 语义
    /// （流式底座恒 false——script 物化不执行，noscript 按 markup，执行门在
    /// shim options）。`quirks_quirks`＝true 时 Quirks 模式种子（C5：context
    /// 文档 compatMode 传播——quirks 下 `<p><table>` 不闭 p）。
    /// https://html.spec.whatwg.org/multipage/parsing.html#html-fragment-parsing-algorithm
    pub fn create(ctx_ns: &str, ctx_local: &str, scripting: bool, quirks_quirks: bool) -> Self {
        let context_qname = markup5ever::QualName::new(
            None,
            markup5ever::Namespace::from(ctx_ns),
            markup5ever::LocalName::from(ctx_local),
        );
        let builder = DomBuilder::with_stream_tracking();
        let mut opts = html5ever::driver::ParseOpts::default();
        opts.tree_builder.scripting_enabled = scripting;
        opts.tree_builder.quirks_mode = if quirks_quirks {
            QuirksMode::Quirks
        } else {
            QuirksMode::NoQuirks
        };
        // k278（wptfyi-html）CDATA 桥接不随会话：预变换按 chunk 会在段跨 chunk
        // 时错切（未闭段内容被提前转义）。FIXME(k358): 外来 context 的跨 chunk
        // CDATA 段（<![CDATA[ … ]]> 分批到达）按 bogus comment 解析；语料面
        // （stream-fragment-context C 族）无此形态。
        let parser = html5ever::parse_fragment(builder, opts, context_qname, Vec::new(), scripting);
        Self {
            parser: Some(parser),
            seen: HashSet::new(),
            text_len: HashMap::new(),
            finished: false,
        }
    }

    /// feed 一个 chunk（tokenizer 增量输入——未完标签/RAWTEXT 跨 chunk 由
    /// html5ever 自持；shim 侧残余持留仅 script 执行时序面）。返回增量 op 流
    /// JSON（`{"ops":[..],"pop":[..]}`）。close 后调用恒返空增量。
    pub fn feed(&mut self, chunk: &str) -> String {
        if self.finished {
            return String::from("{\"ops\":[],\"pop\":[]}");
        }
        let t: StrTendril = chunk.into();
        // TendrilSink::process＝单 chunk 增量输入（tokenizer 处理至缓冲耗尽；
        // 处理中树构建器经 TreeSink 回调即时建树）。
        {
            use tendril::TendrilSink;
            self.parser.as_mut().unwrap().process(t);
        }
        let builder = &self.parser.as_ref().unwrap().tokenizer.sink.sink;
        let out = builder.stream_ops_json(&mut self.seen, &mut self.text_len);
        // 取走 pop 日志（下轮 ops 的 pop 清单仅含新增弹出）。
        builder.stream_take_pops();
        out
    }

    /// 关闭会话（EOF 弹栈——开元素全部完成、RAWTEXT 未闭内容落位）并返回终轮
    /// 增量。消费 self——engine 侧注册表随调移除。close 后 style sheet 门由
    /// 消费端按「close 即全量解门」语义处理（finish 触发的弹栈无 pop 观测口，
    /// 终轮 payload pop 清单恒空）。
    pub fn close(mut self) -> String {
        if self.finished {
            return String::from("{\"ops\":[],\"pop\":[]}");
        }
        self.finished = true;
        // finish 前 last walk：feed 间已建未发节点补发（正常流 feed 即发，此步
        // 通常空）。builder 借用随使用点结束（NLL），随后 parser 被 take 消费。
        let p = self.parser.take().unwrap();
        let pre = {
            let builder = &p.tokenizer.sink.sink;
            let out = builder.stream_ops_json(&mut self.seen, &mut self.text_len);
            builder.stream_take_pops();
            out
        };
        // finish 分解（TendrilSink::finish 同序——drain feed＋tokenizer.end()＋
        // sink.finish()）。k358：EOF 弹栈分册——TreeBuilder::end 对**仍在栈**的
        // 元素逐个 sink.pop（词法未闭 script 的 pop 落账＝「EOF 停滞」标记）；
        // 对照面：词法已闭但被 foreign 闭栈 truncate 静默弹出（SVG script 等，
        // html5ever FIXME#118——`</_>` 臂 `open_elems.truncate` 不产 sink.pop）
        // 不入此册。popEof 下发 shim——close 残余 per-script noExec（未闭 script
        // 停滞不入树执行点；truncate 面 script 仍执行＝SVG script REG 修复）。
        {
            while let markup5ever::interface::TokenizerResult::Script(_) = p.tokenizer.feed(&p.input_buffer) {}
        }
        p.tokenizer.end();
        let eof_pops = p.tokenizer.sink.sink.stream_take_pops();
        let mut doc: Document = {
            use markup5ever::interface::TreeSink;
            p.tokenizer.sink.sink.finish()
        };
        doc.set_scripting_enabled(false);
        // k358：声明式 shadow root 物化（unsafe 流语义——whatwg/dom#831 物化属
        // unsafe API 面；旧 inert 流底座
        // parse_html_fragment_with_scripting_materialized_meta 同制）。DSR 在树
        // 构建期为普通 template（s173 预变换按整串扫描——跨 chunk 值大写形态
        // FIXME(k358): 逐 chunk 预变换会在 tag 跨 chunk 时漏改写（小写值语料面
        // 无感）；close 点整树物化恢复 SR 观测面。空根挂载随 scripting=false 跳
        // （materialized 变体同门）。
        doc.materialize_declarative_shadow_roots();
        // 终轮增量：finish 触发的节点（EOF 弹栈前未完成的 RAWTEXT 文本等）自
        // Document 走查补发（同一 seen/text_len 状态延续）。
        let tail = document_ops_json(&doc, &mut self.seen, &mut self.text_len);
        concat_ops(&pre, &tail, &eof_pops)
    }
}

/// 两 payload 的 ops 数组拼接＋close 终轮 EOF 弹栈册（`popEof` 键——词法未闭
/// 元素标记；pop 清单恒空——EOF 弹栈不属 token 观测面，shim 执行门按 popEof
/// 分册判读）。空臂不产分隔逗号（`[A,]`／`[,B]`／`[,]` 均非法 JSON——
/// JSON.parse 抛错＝整 payload 弃，尾部增量随丢；两臂全空产 `[]`）。
fn concat_ops(a: &str, b: &str, eof_pops: &[NodeId]) -> String {
    let strip_ops = |s: &str| -> String {
        let start = s.find("\"ops\":[").map(|p| p + "\"ops\":[".len()).unwrap_or(0);
        let end = s.rfind("],\"pop\":").unwrap_or(s.len());
        s[start..end].to_string()
    };
    let (a_ops, b_ops) = (strip_ops(a), strip_ops(b));
    let joined = match (a_ops.is_empty(), b_ops.is_empty()) {
        (true, true) => String::new(),
        (true, false) => b_ops,
        (false, true) => a_ops,
        (false, false) => format!("{},{}", a_ops, b_ops),
    };
    let eof_json: Vec<String> = eof_pops.iter().map(|n| n.as_ffi().to_string()).collect();
    format!(
        "{{\"ops\":[{}],\"pop\":[],\"popEof\":[{}]}}",
        joined,
        eof_json.join(",")
    )
}

/// Document 侧走查（close 终轮——finish 后 DomBuilder 已转 Document，同一
/// seen/text_len 状态补发 EOF 增量；op 形与 builder 走查逐字节同协议）。
fn document_ops_json(doc: &Document, seen: &mut HashSet<NodeId>, text_len: &mut HashMap<NodeId, usize>) -> String {
    // 片段根＝文档首个元素子（合成 html 根）；其子＝片段节点层（p＝0）。
    let root = doc.root();
    let frag_root = doc
        .child_nodes(root)
        .into_iter()
        .find(|&c| matches!(doc.get(c).map(|n| &n.kind), Some(NodeKind::Element(_))));
    let Some(frag_root) = frag_root else {
        return String::from("{\"ops\":[],\"pop\":[]}");
    };
    let mut ops: Vec<String> = Vec::new();
    let mut stack: Vec<(NodeId, u64)> = doc
        .child_nodes(frag_root)
        .into_iter()
        .map(|c| (c, 0u64))
        .rev()
        .collect();
    // 走查预算防病态嵌套（builder 走查同章）。
    let mut budget: usize = 65536;
    while let Some((id, p_fid)) = stack.pop() {
        if budget == 0 {
            break;
        }
        budget -= 1;
        let Some(node) = doc.get(id) else { continue };
        match &node.kind {
            NodeKind::Element(e) => {
                if seen.insert(id) {
                    let ns_field = if e.namespace() == HTML_NAMESPACE {
                        String::new()
                    } else {
                        format!(",\"ns\":{}", json_escape(e.namespace()))
                    };
                    let attrs: Vec<String> = e.attributes.iter().map(attr_json).collect();
                    // k358：声明式根条目随宿主 E op 下发（close 物化后 ShadowRoot
                    // 观测面——sr.nodes 内联深条目子树，shim 端
                    // _zwMBuildDeepTreeNode `sr` 字段消费＝_zwAttachDeclarativeSRView
                    // 同机制；引擎侧 shadow_root_entry_json 同形协议）。
                    let sr_field = sr_entry_json(doc, id);
                    ops.push(format!(
                        "{{\"k\":\"E\",\"tag\":{}{},\"attrs\":[{}],\"fid\":{},\"p\":{}{}}}",
                        json_escape(e.local_name()),
                        ns_field,
                        attrs.join(","),
                        id.as_ffi(),
                        p_fid,
                        sr_field,
                    ));
                } else if let Some(sr_obj) = sr_entry_obj(doc, id) {
                    // k358：跨写宿主 SR 补发（feed 期已物化进 seen、close 物化后
                    // SR 观测面后至——不重发 E op，独立 SR op 下发挂载指令；shim
                    // 端按 fid 查 liveMap 挂 own 印记＋ShadowRoot 视图）。
                    ops.push(format!("{{\"k\":\"SR\",\"host\":{},\"sr\":{}}}", id.as_ffi(), sr_obj,));
                }
                // 子续走；template contents 子随宿主内联（builder 走查同形）。
                let kids = doc.child_nodes(id);
                for &c in kids.iter().rev() {
                    stack.push((c, id.as_ffi()));
                }
                let tpl_kids = doc.template_contents_children(id);
                if !tpl_kids.is_empty() {
                    for &c in tpl_kids.iter().rev() {
                        stack.push((c, id.as_ffi()));
                    }
                }
            }
            NodeKind::Text(t) => {
                let cur = t.content.len();
                if seen.insert(id) {
                    ops.push(format!(
                        "{{\"k\":\"T\",\"v\":{},\"fid\":{},\"p\":{}}}",
                        json_escape(&t.content),
                        id.as_ffi(),
                        p_fid,
                    ));
                    text_len.insert(id, cur);
                } else if let Some(prev) = text_len.get(&id)
                    && cur > *prev
                {
                    // ap op 带 to＝首 token 序（同 builder 走查；Document 侧无
                    // token meta 表——走查沿用 seen/text_len，to 缺省 0 位次
                    // 即终轮序，shim 排序自然保尾位）。
                    ops.push(format!(
                        "{{\"k\":\"T\",\"fid\":{},\"ap\":{}}}",
                        id.as_ffi(),
                        json_escape(&t.content[*prev..]),
                    ));
                    text_len.insert(id, cur);
                }
            }
            NodeKind::Comment(c) if seen.insert(id) => {
                ops.push(format!(
                    "{{\"k\":\"C\",\"v\":{},\"fid\":{},\"p\":{}}}",
                    json_escape(&c.content),
                    id.as_ffi(),
                    p_fid,
                ));
            }
            _ => {}
        }
    }
    format!("{{\"ops\":[{}],\"pop\":[]}}", ops.join(","))
}

/// 声明式根条目内核（`{"m":..,"d":..,"c":..,"s":..,"r":..,"rt":..,"sa":..,"asas":..,"nodes":[..]}`；
/// 宿主无根 None）——E op 内联（`,"sr":{..}`）与独立 SR op 共用。
/// shim 端 `_zwAttachDeclarativeSRView` 同机制；引擎侧 `shadow_root_entry_json`
/// 同形协议：mode 键 `m`、状态位 `d`/`c`/`s`、`r`＝shadowrootcustomelementregistry
/// 存在性、referenceTarget `rt`。
fn sr_entry_obj(doc: &Document, host: NodeId) -> Option<String> {
    let sr = doc.shadow_root(host)?;
    let (mode, sa, df, cl, srl, rt, cer, asas) = match doc.get(sr).map(|n| &n.kind) {
        Some(NodeKind::ShadowRoot(d)) => (
            match d.mode {
                ShadowRootMode::Open => "open",
                ShadowRootMode::Closed => "closed",
            },
            match d.slot_assignment {
                SlotAssignment::Manual => "manual",
                SlotAssignment::Named => "named",
            },
            d.delegates_focus,
            d.clonable,
            d.serializable,
            d.reference_target.as_deref(),
            d.custom_element_registry,
            d.adopted_stylesheets.as_deref(),
        ),
        _ => return None,
    };
    // sr 子树深条目（children 嵌套形——_zwMBuildDeepTreeNode nodes 消费形）。
    let entries: Vec<String> = doc
        .child_nodes(sr)
        .iter()
        .filter_map(|&k| doc_entry_deep(doc, k))
        .collect();
    let rt_json = rt.map(json_escape).unwrap_or_else(|| "null".to_string());
    let asas_json = asas.map(json_escape).unwrap_or_else(|| "null".to_string());
    Some(format!(
        "{{\"m\":\"{mode}\",\"d\":{df},\"c\":{cl},\"s\":{srl},\"r\":{cer},\"rt\":{rt_json},\"sa\":\"{sa}\",\"asas\":{asas_json},\"nodes\":[{}]}}",
        entries.join(",")
    ))
}

/// 声明式根条目 E op 内联形（`,"sr":{..}`；无根空串）。
fn sr_entry_json(doc: &Document, host: NodeId) -> String {
    match sr_entry_obj(doc, host) {
        Some(inner) => format!(",\"sr\":{}", inner),
        None => String::new(),
    }
}

/// 深形态单节点条目（sr.nodes 内联——`{"k":"T","v"}` / `{"k":"C","v"}` /
/// `{"k":"E","tag","ns"?,"attrs","children","sr"?}`；引擎侧 `deep_entry_json` 同形
/// 最小实现，无 token meta 字段）。
fn doc_entry_deep(doc: &Document, id: NodeId) -> Option<String> {
    let node = doc.get(id)?;
    match &node.kind {
        NodeKind::Text(t) => Some(format!("{{\"k\":\"T\",\"v\":{}}}", json_escape(&t.content))),
        NodeKind::Comment(c) => Some(format!("{{\"k\":\"C\",\"v\":{}}}", json_escape(&c.content))),
        NodeKind::Element(e) => {
            let ns_field = if e.namespace() == HTML_NAMESPACE {
                String::new()
            } else {
                format!(",\"ns\":{}", json_escape(e.namespace()))
            };
            let attrs: Vec<String> = e.attributes.iter().map(attr_json).collect();
            let sr_field = sr_entry_json(doc, id);
            let kids: Vec<String> = doc
                .child_nodes(id)
                .iter()
                .filter_map(|&k| doc_entry_deep(doc, k))
                .collect();
            // sr_field 自带前导逗号且可能为空——闭括号内拼接（引擎侧同章：
            // 拼闭括号外产非法 JSON、shim JSON.parse 静默回退）。
            Some(format!(
                "{{\"k\":\"E\",\"tag\":{}{},\"attrs\":[{}],\"children\":[{}]{} }}",
                json_escape(e.local_name()),
                ns_field,
                attrs.join(","),
                kids.join(","),
                sr_field,
            ))
        }
        _ => None,
    }
}

/// JSON 字符串字面量（控制字符转义）——与引擎侧 `json_str` 同形最小实现。
pub(crate) fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// 属性条目（`{"n":..,"v":..}` ＋外来 ns 三键 ans/al/ap）——引擎侧
/// `deep_attr_entry_json` 同形。
pub(crate) fn attr_json(a: &markup5ever::Attribute) -> String {
    let qname = match a.name.prefix.as_deref() {
        Some(p) if !p.is_empty() => format!("{}:{}", p, a.name.local.as_ref()),
        _ => a.name.local.to_string(),
    };
    let mut out = format!("{{\"n\":{},\"v\":{}", json_escape(&qname), json_escape(&a.value));
    if !a.name.ns.is_empty() && &*a.name.ns != HTML_NAMESPACE {
        out.push_str(&format!(",\"ans\":{}", json_escape(&a.name.ns)));
        out.push_str(&format!(",\"al\":{}", json_escape(a.name.local.as_ref())));
        if let Some(p) = a.name.prefix.as_deref().filter(|p| !p.is_empty()) {
            out.push_str(&format!(",\"ap\":{}", json_escape(p)));
        }
    }
    out.push('}');
    out
}

#[cfg(test)]
mod k324_stream_ops_tests {
    use super::HtmlStreamSession;

    // 刀k324 契约 pin（wptfyi-html）：document.write 源码尾合并消费的 feed→ops
    // 合并语义（21F 家族翻绿的解析底座面——shim procPayload 按此 op 形落位）。
    // fid 基 4294967296（u32::MAX+1 起的 mock 序号，会话内确定递增）。

    /// 019 流：head 上下文写流半截 `<i` 跨 feed 与源尾 `>Filler Text</i>` 拼合
    /// 出完整元素；写流内 script stash 整装（E＋T 子文＋pop）；EOF 只弹容器。
    #[test]
    fn k324_head_ctx_merge_ops() {
        let mut s = HtmlStreamSession::create("http://www.w3.org/1999/xhtml", "head", false, false);
        let o1 = s.feed("<i");
        assert!(o1.contains("\"ops\":[]"), "半截开标签不产 op：{o1}");
        let o2 = s.feed(">Filler Text</i><script>t.done()</script>\n<div id=\"log\"></div>");
        assert!(o2.contains("\"k\":\"E\",\"tag\":\"i\""), "跨 feed 拼合出 i 元素：{o2}");
        assert!(o2.contains("\"k\":\"T\",\"v\":\"Filler Text\""), "文本兄弟 op：{o2}");
        assert!(o2.contains("\"k\":\"E\",\"tag\":\"script\""), "script 整装入册：{o2}");
        assert!(
            o2.contains("\"pop\":[4294967300,4294967302,4294967305]"),
            "i、script、div 按闭标签顺序出栈：{o2}"
        );
        let o3 = s.close();
        assert!(o3.contains("\"popEof\":[4294967299]"), "EOF 只弹流容器：{o3}");
        assert!(!o3.contains("\"ops\":[{"), "EOF 无残余 op：{o3}");
    }

    /// 020 流：`<body><` ＋源尾 `!--comment-->` 拼合出注释 op；comment/text/
    /// script 即时序（020 断言 body 首子＝comment）。
    #[test]
    fn k324_body_open_ops() {
        let mut s = HtmlStreamSession::create("http://www.w3.org/1999/xhtml", "head", false, false);
        let o1 = s.feed("<body><");
        assert!(o1.contains("\"ops\":[]"), "半截注释不产 op：{o1}");
        let o2 = s.feed("!--comment-->\n<script>x()</script>");
        assert!(o2.contains("\"k\":\"C\",\"v\":\"comment\""), "跨 feed 拼合出注释：{o2}");
        assert!(o2.contains("\"k\":\"E\",\"tag\":\"script\""), "script 整装入册：{o2}");
        assert!(o2.contains("\"pop\":[4294967302]"), "script fid pop：{o2}");
    }

    /// 037 流：`<body><!DOCTYPE html>` 写入在 head 上下文会话中零 op（DOCTYPE
    /// 忽略、body 吞并）；尾脚本照常 E＋T＋pop——落位修复面在 shim（stash 占位
    /// ＋重建），解析层只保证 op 序。
    #[test]
    fn k324_doctype_body_ops() {
        let mut s = HtmlStreamSession::create("http://www.w3.org/1999/xhtml", "head", false, false);
        let o1 = s.feed("<body><!DOCTYPE html>");
        assert!(o1.contains("\"ops\":[]"), "DOCTYPE 写入零 op：{o1}");
        let o2 = s.feed("<script>t.step()</script>");
        assert!(
            o2.contains("\"k\":\"E\",\"tag\":\"script\""),
            "尾脚本 E op（p=0 流容器）：{o2}"
        );
        assert!(o2.contains("\"k\":\"T\",\"v\":\"t.step()\""), "脚本子文 T op：{o2}");
        assert!(o2.contains("\"pop\":[4294967300]"), "script fid pop：{o2}");
        let o3 = s.close();
        assert!(o3.contains("\"popEof\":[4294967299]"), "EOF 只弹流容器：{o3}");
    }
}
