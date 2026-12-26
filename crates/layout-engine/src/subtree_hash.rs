//! 刀 L-a 前置（增量布局战役）：递归子树哈希——管线 memo 键的子树哈希分量。
//!
//! 自底向上 O(n) 单遍：每节点哈希 = FNV(tag + attrs + text + ComputedStyle
//! Debug fp + 子哈希序列（文档序））。覆盖：结构/文本/属性/自身与全部后代的
//! ComputedStyle——管线 memo 键的子树分量完备（build_subtree 2467 行的活上
//! 下文读取面的 doc/styles 维度全覆盖）。
//!
//! 用法（管线 memo 化实装时）：
//!
//! ```ignore
//! let hashes = compute_subtree_hashes(doc, styles);
//! // memo 键 = (node_subtree_hash, parent_ctx_fp, css_epoch, img_fp, env_fp, viewport)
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

/// 自底向上计算全节点子树哈希（O(n) 单遍后序 DFS）。
///
/// 每节点哈希覆盖：tag local name、全部属性（name+value，文档序）、直属文本
/// 内容（逐字符）、自身 ComputedStyle 全字段哈希（`Hash` derive——覆盖字体/继
/// 承/全部样式字段，r1855 教训：text_fp 单独不覆盖字体变更）、子节点子树哈希
/// 序列（文档序）。文档序 + NUL 分隔防拼接碰撞。
///
/// 子节点哈希在父哈希之前入表（后序）——父哈希含子哈希序列，子变更传播至父。
pub fn compute_subtree_hashes(
    doc: &Document,
    styles: &std::collections::HashMap<NodeId, zero_style_system::property::ComputedStyle>,
) -> HashMap<NodeId, u64> {
    let capacity = doc.node_count().max(64);
    let mut map: HashMap<NodeId, u64> = HashMap::with_capacity(capacity);
    let root = doc.root();
    compute_node_hash(doc, styles, root, &mut map);
    map
}

/// 后序递归：先子后父（父哈希含子哈希序列）。
fn compute_node_hash(
    doc: &Document,
    styles: &std::collections::HashMap<NodeId, zero_style_system::property::ComputedStyle>,
    node_id: NodeId,
    map: &mut HashMap<NodeId, u64>,
) -> u64 {
    // 子节点先处理（后序）
    let child_hashes: Vec<u64> = doc
        .child_nodes(node_id)
        .into_iter()
        .map(|child| compute_node_hash(doc, styles, child, map))
        .collect();

    let mut h: u64 = FNV_OFFSET;

    if let Some(node) = doc.get(node_id) {
        match &node.kind {
            NodeKind::Element(e) => {
                // tag local name
                fnv_str(&mut h, e.local_name());
                // 属性（name + value，文档序）
                for a in &e.attributes {
                    fnv_str(&mut h, a.name.local.as_ref());
                    fnv_str(&mut h, &a.value);
                }
            }
            NodeKind::Text(t) => {
                // 文本内容
                fnv_str(&mut h, &t.content);
            }
            _ => {}
        }
    }

    // 自身 ComputedStyle 哈希（Hash derive 全字段覆盖字体/继承/全部样式字段——
    // r1855 教训：text_fp 单独不覆盖字体变更）。Hash 比 Debug format 便宜一个
    // 量级（无分配、无格式化）——管线 memo 键的全页扫描成本关键路径。
    if let Some(cs) = styles.get(&node_id) {
        let mut sh = StyleHasher::default();
        std::hash::Hash::hash(cs, &mut sh);
        fnv_u64(&mut h, std::hash::Hasher::finish(&sh));
    }

    // 子哈希序列（文档序 + 计数分隔防拼接碰撞）
    fnv_u64(&mut h, child_hashes.len() as u64);
    for ch in &child_hashes {
        fnv_u64(&mut h, *ch);
    }

    map.insert(node_id, h);
    h
}

/// 读取单节点子树哈希（memo 键的子树分量）。
pub fn subtree_hash(map: &HashMap<NodeId, u64>, node_id: NodeId) -> Option<u64> {
    map.get(&node_id).copied()
}

#[cfg(test)]
mod tests {
    use super::*;
    use zero_dom::parse_html;

    /// 相同 HTML 两次 parse → 子树哈希逐节点一致（确定性分配验证）。
    #[test]
    fn deterministic_same_input() {
        let doc1 = parse_html("<html><body><div class='a'><span>hello</span></div></body></html>");
        let doc2 = parse_html("<html><body><div class='a'><span>hello</span></div></body></html>");
        let styles = std::collections::HashMap::new();
        let h1 = compute_subtree_hashes(&doc1, &styles);
        let h2 = compute_subtree_hashes(&doc2, &styles);
        // 根哈希一致（同输入确定性）
        assert_eq!(h1[&doc1.root()], h2[&doc2.root()]);
    }

    /// 文本变更 → 该节点及祖先哈希变化（子哈希传播 ✓）。
    #[test]
    fn text_change_propagates() {
        let html = "<html><body><div id='d'><span>hello</span></div></body></html>";
        let doc = parse_html(html);
        let styles = std::collections::HashMap::new();
        let h1 = compute_subtree_hashes(&doc, &styles);
        // 模拟文本变更：重新 parse 变体
        let doc2 = parse_html("<html><body><div id='d'><span>world</span></div></body></html>");
        let h2 = compute_subtree_hashes(&doc2, &styles);
        // span 文本变更 → span 及祖先（div/body/html）哈希全变（根哈希不同）
        assert_ne!(h1[&doc.root()], h2[&doc2.root()]);
    }

    /// 空文档 → 仅根哈希。
    #[test]
    fn empty_document() {
        let doc = parse_html("<html><body></body></html>");
        let styles = std::collections::HashMap::new();
        let h = compute_subtree_hashes(&doc, &styles);
        assert!(h.contains_key(&doc.root()));
    }
}
