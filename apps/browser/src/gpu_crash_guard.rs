//! GPU 崩溃守卫 — 跨启动记忆"缺陷驱动把进程打死"的场景（#342 后续防护）。
//!
//! 背景：缺陷显卡驱动可能在 wgpu 枚举/设备创建阶段段错误直接击穿进程，
//! `GpuRenderer::new_for_window` 的 `Err` 降级路径根本执行不到。本守卫与
//! Firefox `DriverCrashGuard` 同构（简化版）：
//!
//! 1. GPU 初始化前落一份 attempting 标记文件（crashes 预加 1）；
//! 2. 初始化成功或优雅失败（`Err` 可捕获）即删除标记；
//! 3. 下次启动读到残留 attempting 标记 = 上次启动死于 GPU 阶段 → 本次按
//!    CPU 渲染并把标记改写为 retrying；
//! 4. 再下次启动读到 retrying → 放行一次 GPU 重试（偶发崩溃自愈）；
//! 5. 连续 [`CRASH_LATCH_THRESHOLD`] 次崩溃后粘滞 CPU；标记超过
//!    [`RETRY_AFTER_SECS`]（7 天）自动重试一次，用户显式 `--renderer gpu`
//!    也立即重试并清标记。
//!
//! 优先级：显式 `--renderer`/`ZEROWEB_RENDERER` > 崩溃标记 > auto（DX12 默认）。
//! 标记文件位于浏览器数据根（`ZERO_STORAGE_DIR` 同源）。

use zero_render_foundation::config::RenderMode;

/// 标记文件名（位于浏览器数据根目录）。
const MARKER_FILE_NAME: &str = "gpu-crash-guard.json";
/// 连续崩溃达到该次数后粘滞 CPU（此后仅时间窗过期或显式覆盖才重试）。
const CRASH_LATCH_THRESHOLD: u32 = 3;
/// 崩溃标记超过该秒数后允许自动重试一次 GPU（7 天，兜底驱动升级场景）。
const RETRY_AFTER_SECS: u64 = 7 * 24 * 60 * 60;
/// 测试探针环境变量：置 1 时在 GPU 初始化前写完标记后直接 abort 进程，
/// 模拟驱动段错误，用于验证守卫全链路（崩溃 → CPU → 重试 → 粘滞）。
const CRASH_PROBE_ENV: &str = "ZW_GPU_CRASH_PROBE";

/// 标记状态：attempting = GPU 尝试进行中（残留即上次启动死于 GPU 阶段）；
/// retrying = 已补偿过一次 CPU 启动，下次放行 GPU 重试。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MarkerStatus {
    Attempting,
    Retrying,
}

impl MarkerStatus {
    fn as_str(self) -> &'static str {
        match self {
            Self::Attempting => "attempting",
            Self::Retrying => "retrying",
        }
    }

    fn parse(raw: &str) -> Option<Self> {
        match raw {
            "attempting" => Some(Self::Attempting),
            "retrying" => Some(Self::Retrying),
            _ => None,
        }
    }
}

/// 崩溃标记文件内容。
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct CrashMarker {
    status: String,
    /// 已发生的 GPU 阶段崩溃次数（文件在 GPU 尝试前预写 `已有次数 + 1`，
    /// 进程若活着会删除或改写它，残留即代表该次尝试确实死于进程崩溃）。
    crashes: u32,
    /// 最近一次 GPU 尝试的 Unix 时间戳（秒）。
    ts: u64,
}

impl CrashMarker {
    fn new(status: MarkerStatus, crashes: u32, ts: u64) -> Self {
        Self {
            status: status.as_str().to_string(),
            crashes,
            ts,
        }
    }

    fn status(&self) -> Option<MarkerStatus> {
        MarkerStatus::parse(&self.status)
    }
}

/// 纯决策输出：启动时的标记处置。
#[derive(Debug, PartialEq, Eq)]
enum MarkerAction {
    /// 标记不动。
    Keep,
    /// 删除标记（显式 gpu 覆盖）。
    Clear,
    /// 改写标记（attempting → retrying：本次 CPU 启动已补偿，下次放行重试）。
    Rewrite(CrashMarker),
}

/// 启动决策（纯函数，文件 IO 在调用方）：
/// 返回本次实际生效的渲染模式，以及标记处置。
fn startup_decision(
    marker: Option<CrashMarker>,
    explicit_mode: RenderMode,
    explicit: bool,
    now: u64,
) -> (RenderMode, MarkerAction) {
    // 显式 gpu 最高优先：清除标记立即重试（用户要求覆盖守卫）。
    if explicit && explicit_mode == RenderMode::Gpu {
        return (RenderMode::Gpu, MarkerAction::Clear);
    }
    // 非 Auto 请求（显式 cpu，或 wpt-parity 等流程内强制 cpu）不受标记影响：
    // 不发生 GPU 尝试，标记原样保留。
    if explicit_mode != RenderMode::Auto {
        return (explicit_mode, MarkerAction::Keep);
    }
    let Some(marker) = marker else {
        return (RenderMode::Auto, MarkerAction::Keep);
    };
    let Some(status) = marker.status() else {
        // 未知状态按 attempting 处理（保守侧：宁可 CPU 也不放行可疑 GPU）。
        return force_cpu_for_attempting(&marker, now);
    };
    match status {
        // 上次已补偿过 CPU 启动 → 本次放行 GPU 重试（note_gpu_attempt 会把
        // 标记改回 attempting 并保留崩溃计数）。
        MarkerStatus::Retrying => (RenderMode::Auto, MarkerAction::Keep),
        MarkerStatus::Attempting => {
            // 超过重试窗口：直接放行一次 GPU 尝试（note_gpu_attempt 保留崩溃
            // 计数重写标记；再次崩溃则回到粘滞，成功则删除）。
            if now.saturating_sub(marker.ts) >= RETRY_AFTER_SECS {
                tracing::info!(
                    "GPU crash guard: marker expired (crashes={}, age={}d), retrying GPU",
                    marker.crashes,
                    (now - marker.ts) / (24 * 60 * 60)
                );
                return (RenderMode::Auto, MarkerAction::Keep);
            }
            force_cpu_for_attempting(&marker, now)
        }
    }
}

/// attempting 标记的 CPU 决策：达到阈值粘滞（不再重试）；未达阈值则本次 CPU
/// 并把标记改写为 retrying（下次放行一次 GPU 重试）。
fn force_cpu_for_attempting(marker: &CrashMarker, now: u64) -> (RenderMode, MarkerAction) {
    if marker.crashes >= CRASH_LATCH_THRESHOLD {
        tracing::warn!(
            "GPU crash guard: {} consecutive GPU-phase crashes, starting with CPU renderer \
             (retry after 7 days, or launch with explicit --renderer gpu)",
            marker.crashes
        );
        return (RenderMode::Cpu, MarkerAction::Keep);
    }
    tracing::warn!(
        "GPU crash guard: previous launch died during GPU init (crashes={}), starting with \
         CPU renderer this time; GPU retried on next launch",
        marker.crashes
    );
    (
        RenderMode::Cpu,
        MarkerAction::Rewrite(CrashMarker::new(MarkerStatus::Retrying, marker.crashes, now)),
    )
}

/// GPU 崩溃守卫。每次启动构造一次，由 main 注入 BrowserApp。
pub(crate) struct GpuCrashGuard {
    /// 标记文件路径；数据目录不可用时为 None（守卫退化为空操作）。
    path: Option<std::path::PathBuf>,
    /// ZW_GPU_CRASH_PROBE=1：GPU 初始化前 abort 进程（测试探针）。
    crash_probe: bool,
    /// 本次启动是否已写下 attempting 标记（防止同一次启动重复预记崩溃）。
    attempt_written: bool,
    /// 本次启动 GPU 初始化是否已成功（成功后不再写标记）。
    init_ok: bool,
}

impl GpuCrashGuard {
    /// 打开守卫：解析标记路径（浏览器数据根，与存储目录同源）并快照探针环境变量。
    pub fn open() -> Self {
        // default_storage_dir = <数据根>/Storage；标记放数据根本级。
        let path = zero_storage::default_storage_dir()
            .parent()
            .map(|root| root.join(MARKER_FILE_NAME));
        // 进程级稳定配置：启动边界读取一次（准则 #9），不在热路径读 env。
        let crash_probe = std::env::var(CRASH_PROBE_ENV).as_deref() == Ok("1");
        Self {
            path,
            crash_probe,
            attempt_written: false,
            init_ok: false,
        }
    }

    /// 当前 Unix 时间戳（秒）。时钟异常时回退 0（时间窗判定视为"刚发生"）。
    fn unix_now() -> u64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0)
    }

    fn read_marker(&self) -> Option<CrashMarker> {
        let path = self.path.as_ref()?;
        match std::fs::read_to_string(path) {
            Ok(text) => match serde_json::from_str::<CrashMarker>(&text) {
                Ok(marker) => Some(marker),
                Err(e) => {
                    // 损坏的标记按不存在处理，删除以免永久干扰判定。
                    tracing::warn!("GPU crash guard: corrupt marker removed ({e})");
                    let _ = std::fs::remove_file(path);
                    None
                }
            },
            Err(_) => None,
        }
    }

    fn write_marker(&self, marker: CrashMarker) {
        let Some(path) = self.path.as_ref() else {
            return;
        };
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        match serde_json::to_string(&marker) {
            Ok(text) => {
                if let Err(e) = std::fs::write(path, text) {
                    tracing::warn!("GPU crash guard: failed to write marker ({e})");
                }
            }
            Err(e) => tracing::warn!("GPU crash guard: failed to encode marker ({e})"),
        }
    }

    fn clear_marker(&self) {
        if let Some(path) = self.path.as_ref() {
            let _ = std::fs::remove_file(path);
        }
    }

    /// 启动决策：按显式配置与崩溃标记调整渲染模式，并执行标记处置。
    /// 在 BrowserApp 构造前调用。
    pub fn startup_adjust(&mut self, mode: RenderMode, explicit: bool) -> RenderMode {
        let marker = self.read_marker();
        let now = Self::unix_now();
        let (effective, action) = startup_decision(marker, mode, explicit, now);
        match action {
            MarkerAction::Clear => self.clear_marker(),
            MarkerAction::Rewrite(rewritten) => self.write_marker(rewritten),
            MarkerAction::Keep => {}
        }
        effective
    }

    /// GPU 初始化前调用：写下 attempting 标记（崩溃计数预加 1）。
    /// `ZW_GPU_CRASH_PROBE=1` 时写完标记立即 abort 进程，模拟驱动段错误。
    pub fn note_gpu_attempt(&mut self) {
        if self.init_ok || self.attempt_written {
            return;
        }
        self.attempt_written = true;
        let crashes = self.read_marker().map_or(1, |m| m.crashes + 1);
        let marker = CrashMarker::new(MarkerStatus::Attempting, crashes, Self::unix_now());
        tracing::info!("GPU crash guard: attempt marker written (crashes={crashes})");
        self.write_marker(marker);
        if self.crash_probe {
            // 探针：模拟驱动在初始化阶段击穿进程（写标记后、init 前死亡）。
            // 不走 Drop / 子进程清理——与段错误场景一致。
            eprintln!("[ZW_GPU_CRASH_PROBE] aborting before GPU init (marker persisted)");
            std::process::abort();
        }
    }

    /// GPU 初始化成功后调用：删除标记（本启动已证明 GPU 阶段存活）。
    pub fn note_gpu_init_ok(&mut self) {
        self.init_ok = true;
        if self.attempt_written {
            tracing::info!("GPU crash guard: init survived, marker cleared");
            self.clear_marker();
        }
    }

    /// GPU 初始化优雅失败（返回 `Err`）后调用：进程存活，删除预记的崩溃标记，
    /// 避免"可捕获的初始化失败"被误计为崩溃。
    pub fn note_gpu_init_err(&mut self) {
        if self.attempt_written && !self.init_ok {
            tracing::info!("GPU crash guard: init failed gracefully (no crash), marker cleared");
            self.clear_marker();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: u64 = 24 * 60 * 60;
    const T0: u64 = 1_000;

    fn marker(status: MarkerStatus, crashes: u32, ts: u64) -> Option<CrashMarker> {
        Some(CrashMarker::new(status, crashes, ts))
    }

    #[test]
    fn no_marker_proceeds_auto() {
        let (mode, action) = startup_decision(None, RenderMode::Auto, false, T0);
        assert_eq!(mode, RenderMode::Auto);
        assert_eq!(action, MarkerAction::Keep);
    }

    /// wpt-parity 等流程内强制 Cpu（非显式）不受标记影响，也不改写标记。
    #[test]
    fn forced_cpu_bypasses_marker() {
        let (mode, action) = startup_decision(
            marker(MarkerStatus::Attempting, 1, T0),
            RenderMode::Cpu,
            false,
            T0 + DAY,
        );
        assert_eq!(mode, RenderMode::Cpu);
        assert_eq!(action, MarkerAction::Keep);
    }

    #[test]
    fn explicit_gpu_clears_marker() {
        let (mode, action) = startup_decision(marker(MarkerStatus::Attempting, 3, 900), RenderMode::Gpu, true, T0);
        assert_eq!(mode, RenderMode::Gpu);
        assert_eq!(action, MarkerAction::Clear);
    }

    #[test]
    fn explicit_cpu_keeps_marker_and_mode() {
        let (mode, action) = startup_decision(marker(MarkerStatus::Attempting, 3, 900), RenderMode::Cpu, true, T0);
        assert_eq!(mode, RenderMode::Cpu);
        assert_eq!(action, MarkerAction::Keep);
    }

    #[test]
    fn attempting_marker_forces_cpu_and_rewrites_retrying() {
        let (mode, action) = startup_decision(
            marker(MarkerStatus::Attempting, 1, T0),
            RenderMode::Auto,
            false,
            T0 + DAY,
        );
        assert_eq!(mode, RenderMode::Cpu);
        let MarkerAction::Rewrite(rewritten) = action else {
            panic!("expected rewrite to retrying");
        };
        assert_eq!(rewritten.status(), Some(MarkerStatus::Retrying));
        assert_eq!(rewritten.crashes, 1);
    }

    #[test]
    fn retrying_marker_releases_gpu() {
        let (mode, action) = startup_decision(marker(MarkerStatus::Retrying, 1, T0), RenderMode::Auto, false, T0 + DAY);
        assert_eq!(mode, RenderMode::Auto);
        assert_eq!(action, MarkerAction::Keep);
    }

    #[test]
    fn threshold_latches_cpu_without_rewrite() {
        let (mode, action) = startup_decision(
            marker(MarkerStatus::Attempting, CRASH_LATCH_THRESHOLD, T0),
            RenderMode::Auto,
            false,
            T0,
        );
        assert_eq!(mode, RenderMode::Cpu);
        assert_eq!(action, MarkerAction::Keep);
    }

    #[test]
    fn expired_marker_retries_gpu() {
        let (mode, action) = startup_decision(
            marker(MarkerStatus::Attempting, CRASH_LATCH_THRESHOLD, T0),
            RenderMode::Auto,
            false,
            T0 + RETRY_AFTER_SECS,
        );
        assert_eq!(mode, RenderMode::Auto);
        assert_eq!(action, MarkerAction::Keep);
    }

    #[test]
    fn expired_marker_one_day_short_still_forces_cpu() {
        let (mode, _) = startup_decision(
            marker(MarkerStatus::Attempting, CRASH_LATCH_THRESHOLD, T0 + DAY),
            RenderMode::Auto,
            false,
            T0 + DAY + RETRY_AFTER_SECS - 1,
        );
        assert_eq!(mode, RenderMode::Cpu);
    }

    #[test]
    fn unknown_status_treated_conservatively_as_attempting() {
        let corrupt = CrashMarker {
            status: "bogus".to_string(),
            crashes: 1,
            ts: T0,
        };
        let (mode, action) = startup_decision(Some(corrupt), RenderMode::Auto, false, T0 + DAY);
        assert_eq!(mode, RenderMode::Cpu);
        assert!(matches!(action, MarkerAction::Rewrite(_)));
    }

    fn temp_guard(tag: &str) -> (GpuCrashGuard, std::path::PathBuf, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!(
            "zw-gpu-guard-test-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(MARKER_FILE_NAME);
        let guard = GpuCrashGuard {
            path: Some(path.clone()),
            crash_probe: false,
            attempt_written: false,
            init_ok: false,
        };
        (guard, path, dir)
    }

    fn read_marker_file(path: &std::path::Path) -> CrashMarker {
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
    }

    #[test]
    fn attempt_marker_persists_and_increments_crashes() {
        let (guard, path, dir) = temp_guard("persist");
        let mut guard = guard;
        guard.note_gpu_attempt();
        assert_eq!(read_marker_file(&path).crashes, 1);
        assert_eq!(read_marker_file(&path).status(), Some(MarkerStatus::Attempting));

        // 第二次启动的守卫实例读到残留标记后再尝试 → 计数递增。
        let mut guard2 = GpuCrashGuard {
            path: Some(path.clone()),
            crash_probe: false,
            attempt_written: false,
            init_ok: false,
        };
        guard2.note_gpu_attempt();
        assert_eq!(read_marker_file(&path).crashes, 2);

        // 初始化成功 → 标记删除。
        guard2.note_gpu_init_ok();
        assert!(!path.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn graceful_init_err_clears_marker_without_counting_crash() {
        let (guard, path, dir) = temp_guard("graceful");
        let mut guard = guard;
        guard.note_gpu_attempt();
        assert!(path.exists());
        guard.note_gpu_init_err();
        assert!(!path.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 全链路状态机：attempting → (CPU 补偿改写) retrying → (GPU 重试) attempting
    /// → 计数达阈值粘滞。每次模拟启动都用全新守卫实例（与生产 open() 时机一致）。
    #[test]
    fn state_machine_cycle_across_launches() {
        let (guard, path, dir) = temp_guard("cycle");
        let path_for = || GpuCrashGuard {
            path: Some(path.clone()),
            crash_probe: false,
            attempt_written: false,
            init_ok: false,
        };

        // L1：首次 GPU 尝试 → attempting(1)。
        let mut g = guard;
        g.note_gpu_attempt();
        drop(g);
        assert_eq!(read_marker_file(&path).crashes, 1);

        // L2：读到 attempting → CPU + 改写 retrying。
        let mut g = path_for();
        let mode = g.startup_adjust(RenderMode::Auto, false);
        drop(g);
        assert_eq!(mode, RenderMode::Cpu);
        assert_eq!(read_marker_file(&path).status(), Some(MarkerStatus::Retrying));

        // L3：读到 retrying → 放行 GPU；尝试预记 crashes+1（探针关）。
        let mut g = path_for();
        let mode = g.startup_adjust(RenderMode::Auto, false);
        assert_eq!(mode, RenderMode::Auto);
        g.note_gpu_attempt();
        assert_eq!(read_marker_file(&path).crashes, 2);
        assert_eq!(read_marker_file(&path).status(), Some(MarkerStatus::Attempting));

        // L4：又崩了一次后（模拟残留）→ CPU + retrying。
        let mut g = path_for();
        let mode = g.startup_adjust(RenderMode::Auto, false);
        drop(g);
        assert_eq!(mode, RenderMode::Cpu);
        assert_eq!(read_marker_file(&path).status(), Some(MarkerStatus::Retrying));

        // L5：重试 GPU，crashes 达阈值。
        let mut g = path_for();
        let mode = g.startup_adjust(RenderMode::Auto, false);
        assert_eq!(mode, RenderMode::Auto);
        g.note_gpu_attempt();
        assert_eq!(read_marker_file(&path).crashes, CRASH_LATCH_THRESHOLD);

        // L6：粘滞 CPU，标记不再改写（等待时间窗/显式覆盖）。
        let mut g = path_for();
        let mode = g.startup_adjust(RenderMode::Auto, false);
        drop(g);
        assert_eq!(mode, RenderMode::Cpu);
        assert_eq!(read_marker_file(&path).status(), Some(MarkerStatus::Attempting));

        // 显式 gpu：清除标记，立即放行。
        let mut g = path_for();
        let mode = g.startup_adjust(RenderMode::Gpu, true);
        assert_eq!(mode, RenderMode::Gpu);
        assert!(!path.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
