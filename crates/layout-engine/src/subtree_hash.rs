//! 刀 L-a 前置（增量布局战役）：递归子树哈希——管线 memo 键的子树哈希分量。
//!
//! 双层缓存 + 增量维护（真页成本定谳：全页重哈希 40-100ms/代净负 → 仅改节点
//! + 祖先链传播为唯一可行形态）：
//!
//! - `own` 层：FNV(tag + attrs + text + 自身 ComputedStyle 全字段哈希)——昂贵
//!   部分（~26-48µs/节点），仅级联 changed set 内节点重算。
//! - `sub` 层：FNV(own + 子节点数 + 子节点 sub 哈希序列)——廉价（~1µs/祖先），
//!   祖先链传播 + 收敛早退（重算值不变即停止上行）。
//!
//! 用法：
//!
//! ```ignore
//! let mut cache = build_full(doc, styles);            // 引导（首次/换代）
//! cache.update_changed(doc, styles, &changed);        // 每代际增量（~1-5ms）
//! let h = cache.sub_hash(node_id);                    // memo 键的子树分量
//! ```

use std::collections::HashMap;

use zero_dom::{Document, NodeId, NodeKind};

const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

fn fnv_byte(h: &mut u64, byte: u8) {
    *h ^= u64::from(byte);
    *h = h.wrapping_mul(FNV_PRIME);
}

fn fnv_str(h: &mut u64, s: &str) {
    for byte in s.as_bytes() {
        fnv_byte(h, *byte);
    }
    // NUL 分隔（防 "ab"+"c" 与 "a"+"bc" 碰撞）
    fnv_byte(h, 0);
}

fn fnv_u64(h: &mut u64, v: u64) {
    for byte in v.to_le_bytes() {
        fnv_byte(h, byte);
    }
}

/// FNV-1a `std::hash::Hasher` 实现——ComputedStyle 哈希的快速通道（指纹用途
/// 无强抗碰撞要求，FNV64 足够；DefaultHasher/SipHash 约慢 2×）。
#[derive(Default)]
struct StyleHasher(u64);

impl std::hash::Hasher for StyleHasher {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        let mut h = self.0;
        for b in bytes {
            h ^= u64::from(*b);
            h = h.wrapping_mul(FNV_PRIME);
        }
        self.0 = h;
    }
}

/// 双层子树哈希缓存。
///
/// `instance` = Document 实例守卫（NodeId 按 Document 分配——换代后同 NodeId
/// 指向不同节点，缓存必须整体废弃重建；消费方比对 `doc.instance_id()`）。
pub struct SubtreeHashCache {
    own: HashMap<NodeId, u64>,
    sub: HashMap<NodeId, u64>,
    instance: u64,
}

/// 自身层哈希：tag local name + 全部属性（name+value，文档序）+ 直属文本 +
/// 自身 ComputedStyle 全字段哈希（`Hash` derive——覆盖字体/继承/全部样式字段，
/// r1855 教训：text_fp 单独不覆盖字体变更）。不含子节点信息。
fn compute_own_hash(
    doc: &Document,
    styles: &std::collections::HashMap<NodeId, zero_style_system::property::ComputedStyle>,
    node_id: NodeId,
) -> u64 {
    let mut h: u64 = FNV_OFFSET;
    if let Some(node) = doc.get(node_id) {
        match &node.kind {
            NodeKind::Element(e) => {
                fnv_str(&mut h, e.local_name());
                for a in &e.attributes {
                    fnv_str(&mut h, a.name.local.as_ref());
                    fnv_str(&mut h, &a.value);
                }
            }
            NodeKind::Text(t) => {
                fnv_str(&mut h, &t.content);
            }
            _ => {}
        }
    }
    if let Some(cs) = styles.get(&node_id) {
        let mut sh = StyleHasher::default();
        std::hash::Hash::hash(cs, &mut sh);
        let style_h = std::hash::Hasher::finish(&sh);
        if std::env::var("ZW_SUBTREE_HASH_TRACE").is_ok() {
            eprintln!("[ownfn] nid={node_id:?} style_hash={style_h}");
        }
        fnv_u64(&mut h, style_h);
    }
    h
}

/// 子树层哈希：FNV(own + 子节点数 + 子节点 sub 哈希序列（文档序）)。
/// 子节点 own/sub 缺项时现场补算（新建节点——保守正确）。
fn compute_sub_hash(
    doc: &Document,
    styles: &std::collections::HashMap<NodeId, zero_style_system::property::ComputedStyle>,
    cache: &mut SubtreeHashCache,
    node_id: NodeId,
) -> u64 {
    let own = match cache.own.get(&node_id) {
        Some(v) => *v,
        None => {
            let v = compute_own_hash(doc, styles, node_id);
            cache.own.insert(node_id, v);
            v
        }
    };
    let mut h: u64 = FNV_OFFSET;
    fnv_u64(&mut h, own);
    let children = doc.child_nodes(node_id);
    fnv_u64(&mut h, children.len() as u64);
    for child in &children {
        let ch = match cache.sub.get(child) {
            Some(v) => *v,
            None => compute_sub_hash(doc, styles, cache, *child),
        };
        fnv_u64(&mut h, ch);
    }
    // 子树哈希入表（build_full 全集填充的落点——增量传播亦复用此插入）
    cache.sub.insert(node_id, h);
    h
}

/// 引导：自底向上全节点双填充（O(n) 单遍后序 DFS）。首次/换代（instance 守卫
/// 失配）时调用。
pub fn build_full(
    doc: &Document,
    styles: &std::collections::HashMap<NodeId, zero_style_system::property::ComputedStyle>,
) -> SubtreeHashCache {
    let mut cache = SubtreeHashCache {
        own: HashMap::with_capacity(doc.node_count().max(64)),
        sub: HashMap::with_capacity(doc.node_count().max(64)),
        instance: doc.instance_id(),
    };
    let root = doc.root();
    compute_sub_hash(doc, styles, &mut cache, root);
    cache
}

impl SubtreeHashCache {
    /// 刀 9j：空缓存（per-instance LRU 槽新建态——instance 守卫失配触发 bootstrap）。
    pub fn empty() -> Self {
        Self {
            own: HashMap::new(),
            sub: HashMap::new(),
            instance: 0,
        }
    }

    /// 增量维护：`changed` 内节点重算 own 层（仅改节点付 ~26-48µs），祖先链
    /// 传播重算 sub 层（~1µs/祖先）+ 收敛早退（重算值不变即停止上行）。
    ///
    /// 前置：`doc.instance_id()` 与缓存 instance 一致（换代须整体 `build_full`）。
    /// changed 集外的节点（未变更）不触碰——全页成本 O(改节点 × own + 唯一祖先
    /// 链 × sub)。
    pub fn update_changed(
        &mut self,
        doc: &Document,
        styles: &std::collections::HashMap<NodeId, zero_style_system::property::ComputedStyle>,
        changed: &[NodeId],
    ) {
        debug_assert_eq!(self.instance, doc.instance_id(), "换代须 build_full 重建缓存");
        // 1. own 层重算（仅改节点）；own 未变的节点跳过 sub 传播（收敛零成本）
        let mut dirty: Vec<NodeId> = Vec::with_capacity(changed.len());
        for &nid in changed {
            if doc.get(nid).is_none() {
                continue;
            }
            let own = compute_own_hash(doc, styles, nid);
            if std::env::var("ZW_SUBTREE_HASH_TRACE").is_ok() {
                eprintln!(
                    "[own] nid={nid:?} cached={:?} fresh={own} in_map={}",
                    self.own.get(&nid),
                    styles.get(&nid).is_some()
                );
            }
            if self.own.get(&nid) != Some(&own) {
                self.own.insert(nid, own);
                dirty.push(nid);
            }
        }
        // 2. 祖先链传播（值收敛早退——重算值不变即停止上行）。
        // 注意：不用 seen 集早退——多改节点共享祖先时，先传播者会以兄弟陈旧值
        // 计算祖先（错值入库）；值收敛保证末次传播（此时全部兄弟已新鲜）必然
        // 重算出正确值，终态与全量构建逐位一致（incremental_matches_full 判据）。
        for &start in &dirty {
            let mut cur = Some(start);
            while let Some(c) = cur {
                // old 必须在 compute 之前读取——compute_sub_hash 内部会就地插入
                // 新值，后读恒相等 → 收敛早退必触发 → 祖先链零传播（本战役首个
                // 失败版本的根因，incremental_matches_full 判据捕获）。
                let old = self.sub.get(&c).copied();
                let new_sub = compute_sub_hash(doc, styles, self, c);
                if std::env::var("ZW_SUBTREE_HASH_TRACE").is_ok() {
                    eprintln!("[prop] start={start:?} at={c:?} old={old:?} new=Some({new_sub})");
                }
                if old == Some(new_sub) {
                    break;
                }
                cur = doc.parent_node(c);
            }
        }
    }

    /// 读取单节点子树哈希（memo 键的子树分量）。缺项（新建节点未传播到）返回
    /// None——调用方回退全量（保守正确）。
    pub fn sub_hash(&self, node_id: NodeId) -> Option<u64> {
        self.sub.get(&node_id).copied()
    }

    /// Document 实例守卫读取（消费方换代检测）。
    pub fn instance(&self) -> u64 {
        self.instance
    }
}

/// 旧 API（单层 map）——保留既有探针消费面；语义 = build_full().sub 全集。
pub fn compute_subtree_hashes(
    doc: &Document,
    styles: &std::collections::HashMap<NodeId, zero_style_system::property::ComputedStyle>,
) -> HashMap<NodeId, u64> {
    let cache = build_full(doc, styles);
    cache.sub
}

#[cfg(test)]
mod tests {
    use super::*;
    use zero_dom::parse_html;

    type Styles = std::collections::HashMap<NodeId, zero_style_system::property::ComputedStyle>;

    /// 增量维护后与全新全量构建逐节点一致（memo 正确性的核心判据）。
    #[test]
    fn incremental_matches_full() {
        let doc = parse_html(
            "<html><body><div id='a'><span>s1</span><p>paragraph</p></div>\
             <div id='b'><ul><li>one</li><li>two</li></ul></div></body></html>",
        );
        let mut styles: Styles = std::collections::HashMap::new();
        // 全量基线
        let full0 = build_full(&doc, &styles);
        // 模拟级联变更：给 3 个节点写入新样式（body/div#a/li 各一）
        let all: Vec<NodeId> = collect_all(&doc, doc.root());
        assert!(all.len() >= 6);
        for (i, nid) in all.iter().enumerate().skip(2).take(3) {
            let mut cs = zero_style_system::property::ComputedStyle::default();
            cs.color = zero_style_system::property::types::ColorValue::Rgba(i as u8, 10, 20, 255);
            styles.insert(*nid, cs);
        }
        // 路径 B：全量重建
        let full1 = build_full(&doc, &styles);
        // 路径 A：增量维护（变更集 = 刚插入样式的 3 节点）
        let changed: Vec<NodeId> = all.iter().skip(2).take(3).copied().collect();
        let mut inc = full0;
        inc.update_changed(&doc, &styles, &changed);
        // 逐节点一致（memo 正确性判据：增量维护 == 全量构建）
        for nid in &all {
            assert_eq!(
                inc.sub.get(nid),
                full1.sub.get(nid),
                "sub 哈希增量 != 全量（node {nid:?}）"
            );
            assert_eq!(
                inc.own.get(nid),
                full1.own.get(nid),
                "own 哈希增量 != 全量（node {nid:?}）"
            );
        }
        assert_eq!(inc.sub.len(), full1.sub.len());
    }

    /// 二次增量（无变更集交集的节点集）仍与全量一致。
    #[test]
    fn second_incremental_matches_full() {
        let doc =
            parse_html("<html><body><div id='a'><span>s1</span></div><div id='b'><span>s2</span></div></body></html>");
        let mut styles: Styles = std::collections::HashMap::new();
        let all: Vec<NodeId> = collect_all(&doc, doc.root());
        let mut cs = zero_style_system::property::ComputedStyle::default();
        cs.color = zero_style_system::property::types::ColorValue::Rgba(1, 2, 3, 255);
        styles.insert(all[2], cs.clone());
        let full0 = build_full(&doc, &styles);
        let mut inc = full0;
        inc.update_changed(&doc, &styles, &[all[2]]);
        // 第二次变更：另一节点
        let mut cs2 = zero_style_system::property::ComputedStyle::default();
        cs2.color = zero_style_system::property::types::ColorValue::Rgba(9, 9, 9, 255);
        styles.insert(all[3], cs2);
        let full1 = build_full(&doc, &styles);
        inc.update_changed(&doc, &styles, &[all[3]]);
        for nid in &all {
            assert_eq!(inc.sub.get(nid), full1.sub.get(nid), "node {nid:?}");
        }
        // 无关节点（重复 update 同一 changed）零传播：sub 与全量仍一致
        inc.update_changed(&doc, &styles, &[all[3]]);
        for nid in &all {
            assert_eq!(inc.sub.get(nid), full1.sub.get(nid), "repeat node {nid:?}");
        }
    }

    /// 相同 HTML 两次 parse → 子树哈希逐节点一致（确定性分配验证）。
    #[test]
    fn deterministic_same_input() {
        let doc1 = parse_html("<html><body><div class='a'><span>hello</span></div></body></html>");
        let doc2 = parse_html("<html><body><div class='a'><span>hello</span></div></body></html>");
        let styles: Styles = std::collections::HashMap::new();
        let h1 = compute_subtree_hashes(&doc1, &styles);
        let h2 = compute_subtree_hashes(&doc2, &styles);
        assert_eq!(h1[&doc1.root()], h2[&doc2.root()]);
    }

    /// 文本变更 → 根哈希变化（子哈希传播 ✓）。
    #[test]
    fn text_change_propagates() {
        let doc = parse_html("<html><body><div id='d'><span>hello</span></div></body></html>");
        let styles: Styles = std::collections::HashMap::new();
        let h1 = compute_subtree_hashes(&doc, &styles);
        let doc2 = parse_html("<html><body><div id='d'><span>world</span></div></body></html>");
        let h2 = compute_subtree_hashes(&doc2, &styles);
        assert_ne!(h1[&doc.root()], h2[&doc2.root()]);
    }

    /// 空文档 → 仅根哈希。
    #[test]
    fn empty_document() {
        let doc = parse_html("<html><body></body></html>");
        let styles: Styles = std::collections::HashMap::new();
        let h = compute_subtree_hashes(&doc, &styles);
        assert!(h.contains_key(&doc.root()));
    }

    /// 前序收集全节点（测试辅助）。
    fn collect_all(doc: &Document, node: NodeId) -> Vec<NodeId> {
        let mut out = vec![node];
        for c in doc.child_nodes(node) {
            out.extend(collect_all(doc, c));
        }
        out
    }
}
