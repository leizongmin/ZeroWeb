//! Shared ZeroWeb renderer role entry points.

mod caret_glyphs;
mod compositor_publish_thread;
mod error_page;
mod font_payloads;
mod ipc_fetch;
mod ipc_image_batch;
mod ipc_indexed_db;
mod ipc_service_worker;
pub mod js_worker;
#[cfg(target_os = "macos")]
mod macos_app;
// T79 返修：曾因唯一调用方（runtime.rs 录数块）在 alloc-trace feature 内而随
// feature 门控；T79 内存归因仪拍（ZW_RENDERER_MEM_TRACE 时序仪拍，default 构建）
// 成为第二调用方后解除门控——两调用方都在位，default 构建无 dead_code。
// T104 G2 半刀：仪拍采样点自 js worker 线程迁 renderer 主环（mem_trace 模块）。
mod malloc_stats;
// T108 三通道改码仪拍（V8 per-space／malloc_info 分 arena 账／maps 差分；env 门控）。
mod mem_diag;
mod mem_reclaim;
mod mem_trace;
mod page_scripts;
mod paint_export;
mod query_overrides;
#[path = "runtime.rs"]
mod runtime;
mod sandbox;
mod script_prefetch;
mod service_worker_host;
mod text_metrics;
// M3-S1a：页面真线程 worker 宿主（ZW_THREADED_WORKERS flag 门控装填）。
mod worker_host;

/// Android 角色进程取证日志（__android_log_write，tag ZW-RENDERER；stderr 在
/// 非 shell 进程不进 logcat，显式写入才能取证——2026-12-26 帧陈旧排查引入）。
#[cfg(target_os = "android")]
pub fn zw_android_log(text: &str) {
    use std::os::raw::{c_char, c_int};
    #[link(name = "log")]
    unsafe extern "C" {
        fn __android_log_write(prio: c_int, tag: *const c_char, text: *const c_char) -> c_int;
    }
    let mut payload = text.as_bytes().to_vec();
    payload.push(0);
    let tag = b"ZW-RENDERER\0";
    unsafe {
        __android_log_write(4, tag.as_ptr() as *const c_char, payload.as_ptr() as *const c_char);
    }
}
pub use runtime::{parse_renderer_launch, run_desktop_role};
// 生产编码入口导出：集成测试钉住「renderer 编码 → IPC 图元快照 → browser 解码」
// 边界保真（多进程/单进程一致性常驻断言，见 tests/integration clearfix_multiprocess_parity）。
pub use paint_export::paint_snapshot_from_primitives;

// macos_app 经 `super::RendererRuntime` 引用；仅 macOS 编译该模块，故 cfg 门控防 linux dead_code。
#[cfg(target_os = "macos")]
pub(crate) use runtime::RendererRuntime;

#[cfg(target_os = "android")]
pub use runtime::run_android_role;

// T62/G4 先导分配仪器：默认不编译（非默认 feature `alloc-trace`），产品构建
// 零代码、零数据、分配路径不变；接线（#[global_allocator] + env 快照初始化）
// 在 bin 入口 main.rs——bin 作用域，lib 下游与 lib 测试不带包装分配器。
#[cfg(feature = "alloc-trace")]
pub mod alloc_trace;

/// T79 S9：分配器滞留收敛单符号导出（bin 最早时机调用；[`mem_reclaim`] 模块
/// 本体保持私有）。
pub use mem_reclaim::tune_malloc_retention_policy;

// T78 域账面（读数式）：发布点录数 + dump 点快照，随 alloc-trace dump 落盘。
// 同 feature 门（ armed 与 alloc_trace 同源），产品构建零代码。
#[cfg(feature = "alloc-trace")]
mod mem_ledger;

#[cfg(test)]
#[path = "gpu_isolation_tests.rs"]
mod gpu_isolation_tests;

#[cfg(test)]
#[path = "identity_bridge_tests_s48.rs"]
mod identity_bridge_tests_s48;
