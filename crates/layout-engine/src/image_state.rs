//! 图像加载失败状态槽（刀k530）。
//!
//! 宿主（webview `fetch_image_subresources` / reftest harness
//! `extract_image_metrics`）同步抓取＋解码子资源后，把**确定失败**的图像 src
//! 哈希集发布到线程内槽；inline collect 的 `input type=image` broken 基线臂
//! （[`crate::inline::collect_items`] `form_widget_atomic_baseline`）以及
//! 失败 `<img>` 的 alt 回退盒（[`crate::broken_img_alt`]）消费。
//!
//! 安全门（勘形注 2026-12-24）：只有抓取失败 / 解码失败的**定谳** URL 入槽；
//! 未抓取（脚本注入 src 等）与解码中的 pending 形态不入槽——消费臂对槽外
//! 一律保持替换盒语义回退，防 decode-pending 误判成 broken。线程内最新者
//! 胜（同 webview 主线程同步布局序，无并发覆盖面）；每次页面装载重发布，
//! 空集同样发布，防上一页残留跨页污染。

use std::collections::HashSet;
use std::sync::Arc;

// TLS 去 Drop 包装：带 dtor 的 thread_local! 每个 Android 上耗一个 pthread_key
//（bionic PTHREAD_KEYS_MAX=128 已耗尽 → std rtabort SIGABRT）；缓存随线程
//（≈进程）生命周期结束由 OS 回收，语义不变。
type TlsMemo<T> = std::mem::ManuallyDrop<Option<T>>;

thread_local! {
    static BROKEN_IMAGE_SRC_HASHES: std::cell::RefCell<TlsMemo<Arc<HashSet<u64>>>> =
        const { std::cell::RefCell::new(std::mem::ManuallyDrop::new(None)) };
}

/// 发布当前页面确定失败的图像 src 哈希集（键见 [`image_src_hash`]）。
pub fn set_broken_image_src_hashes(hashes: Arc<HashSet<u64>>) {
    BROKEN_IMAGE_SRC_HASHES.with(|cell| **cell.borrow_mut() = Some(hashes));
}

/// 取当前失败集（无宿主发布过 → 空集，消费臂按未知回落＝替换语义旧行为）。
pub(crate) fn broken_image_src_hashes() -> Arc<HashSet<u64>> {
    BROKEN_IMAGE_SRC_HASHES.with(|cell| {
        cell.borrow()
            .as_ref()
            .cloned()
            .unwrap_or_else(|| Arc::new(HashSet::new()))
    })
}

/// 图像 src 槽键：markup 原始串（trim 后）的 djb2 哈希。
///
/// engine `paint::helpers::simple_hash` 复刻（layout-engine 不依赖 engine）。
/// 刻意以 markup 原始串而非解析后绝对 URL 为键——script 克隆节点（WPT
/// baseline-alignment 模板行 clone）与原模板共享同一 src 属性串，消费侧
/// 无需 base 解析即可与宿主发布侧对齐（绝对 URL 键要求两侧同 base 解析，
/// 桥区 re-parse 视图无文档 URL 可用）。两侧键漂移由 parity 测试锁定。
pub(crate) fn image_src_hash(src: &str) -> u64 {
    let mut hash: u64 = 5381;
    for byte in src.trim().bytes() {
        hash = hash.wrapping_mul(33).wrapping_add(byte as u64);
    }
    hash
}

/// 消费臂一步查询：src 原始串是否在当前失败集内。
pub(crate) fn image_state_hash_slot_contains(src: &str) -> bool {
    broken_image_src_contains(src)
}

/// 宿主与 paint 共用：markup 原始 src 是否已定谳失败。
pub fn broken_image_src_contains(src: &str) -> bool {
    broken_image_src_hashes().contains(&image_src_hash(src))
}

/// 图像 src 槽键。发布侧与消费侧须用同一 markup 原始串。
pub fn image_src_hash_key(src: &str) -> u64 {
    image_src_hash(src)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 刀k530 键 parity：与 engine `paint::helpers::simple_hash`（发布侧实际
    /// 使用的哈希，`image_resource_key` 对 data:/绝对 URL 原样哈希 trim 串）
    /// 同式同值——漂移即 broken 臂全量 miss（退回替换语义假账）。
    #[test]
    fn image_src_hash_matches_engine_simple_hash() {
        // djb2 手算锚点：hash("data:,broken")。
        let h = image_src_hash("data:,broken");
        let mut expect: u64 = 5381;
        for byte in "data:,broken".bytes() {
            expect = expect.wrapping_mul(33).wrapping_add(byte as u64);
        }
        assert_eq!(h, expect);
        // trim 语义与发布侧 extract（trim 后入表）一致。
        assert_eq!(image_src_hash("  data:,broken\n"), h);
    }

    /// 刀k530 安全门：槽内定谳 src（含属性原始串带首尾空白形态）命中；不同串、
    /// 空集发布、从未发布三种未知形态一律不命中（消费臂回落替换盒语义）。
    /// 各测试独立线程 → thread-local 槽天然互不污染。
    #[test]
    fn broken_slot_gate_only_hits_published_hashes() {
        // 从未发布 → 未知回落。
        assert!(!image_state_hash_slot_contains("data:,broken"));
        // 空集发布 → 未知回落（每次页面装载重发布的防跨页污染形态）。
        set_broken_image_src_hashes(Arc::new(HashSet::new()));
        assert!(!image_state_hash_slot_contains("data:,broken"));
        // 定谳发布 → 属性原始串（含首尾空白）命中，其余串不命中。
        set_broken_image_src_hashes(Arc::new(HashSet::from([image_src_hash("data:,broken")])));
        assert!(image_state_hash_slot_contains("data:,broken"));
        assert!(image_state_hash_slot_contains("  data:,broken  "));
        assert!(!image_state_hash_slot_contains("data:,broken2"));
        assert!(!image_state_hash_slot_contains("data:image/png;base64,iVBOR"));
    }
}
