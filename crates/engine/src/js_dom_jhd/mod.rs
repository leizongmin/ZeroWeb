//! JS 堆 DOM 内核（JHD）——`docs/specs/js-heap-dom-rfc.md` 阶段 1 P0 骨架。
//!
//! 页面可见 DOM 为 V8 堆内真实 JS 对象（[`kernel_script`] 提供的 class 层次），
//! 消灭 shim proxy→wire→Rust 的逐操作往返（25-30x 读税，见 RFC §1 证据链）。
//! Rust 布局/渲染经既有 `DomMutation` drain 管线消费变更（零改动订阅者）。
//!
//! - kill-switch：`ZW_JHD=1` 启用（迁移期默认关——legacy shim document 零变化）
//! - 写路径：JHD 方法同步记录 `DomMutation`（经既有 `__zw_set_attr` 等 wire 回调
//!   直接入队，复用 S-C.0/C.1 漏斗协议）
//! - 读路径：本地字段（已迁移域 D1-D3）；身份键 `__zwSel`/`__zwHandle` 供未迁移
//!   legacy 域经 wire 通道寻址（RFC §5.3 双世界桥）

/// kill-switch：`ZW_JHD=1` 启用 JHD document（迁移期默认关——legacy 零变化）。
/// RFC §5.6：回退粒度为整体（域级开关的复杂度大于收益）。
pub fn jhd_enabled() -> bool {
    std::env::var("ZW_JHD").as_deref() == Ok("1")
}

/// JHD 内核脚本（类层次 + bootstrap 装载 + P0 域面）。
/// 由宿主在 `jhd_enabled()` 时 execute 进持久 Context（替代 shim 装载）。
pub fn kernel_script() -> &'static str {
    include_str!("kernel.js")
}

#[cfg(test)]
#[cfg(test)]
mod tests;
