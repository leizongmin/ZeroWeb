//! Android JNI entry points for the ZeroWeb browser host.

mod facade;

/// 新版 bionic（Android 14+/API 34+ 逐步移除）不再导出 `__clear_cache`，而
/// 预编译 V8 静态库（aarch64）的 JIT 代码仍带该 UND 引用——真机 dlopen 时
/// 缺符号直接闪退（UnsatisfiedLinkError，2026-12-26 荣耀 FAP-AN00/Android 17
/// 实证；x86_64 无此引用不受影响）。导出同语义实现：逐 64B cache line
/// `dc cvau`（数据缓存清理到 PoU）+ `ic ivau`（指令缓存失效），`dsb ish` /
/// `isb` 收尾——bionic/glibc `__aarch64_sync_cache_range` 同款序列。
#[cfg(all(target_os = "android", target_arch = "aarch64"))]
mod clear_cache_shim {
    #[unsafe(no_mangle)]
    unsafe extern "C" fn __clear_cache(begin: *mut u8, end: *mut u8) {
        let start = (begin as usize) & !63;
        let stop = end as usize;
        if stop <= start {
            return;
        }
        let mut line = start;
        while line < stop {
            core::arch::asm!(
                "dc cvau, {addr}",
                "ic ivau, {addr}",
                addr = in(reg) line,
                options(nostack, preserves_flags)
            );
            line += 64;
        }
        core::arch::asm!("dsb ish", options(nostack));
        core::arch::asm!("isb", options(nostack));
    }
}

/// Android panic 取证：panic=abort 的 cdylib stderr 不进 logcat，std 内部
/// rtabort（如 TLS key 注册失败 LazyKey::lazy_init rtassert）的消息经
/// `__android_log_write` 落 logcat（tag ZW-PANIC），供 `adb logcat -s ZW-PANIC`
/// 取证（2026-12-26 renderer SIGABRT 排查引入）。主进程（load_profile）与
/// 角色进程（nativeRunRole）入口各调一次 install，幂等。
#[cfg(target_os = "android")]
pub(crate) mod panic_logcat {
    use std::sync::OnceLock;

    #[link(name = "log")]
    unsafe extern "C" {
        fn __android_log_write(
            prio: std::ffi::c_int,
            tag: *const std::ffi::c_char,
            text: *const std::ffi::c_char,
        ) -> std::ffi::c_int;
    }

    const ANDROID_LOG_ERROR: std::ffi::c_int = 6;

    pub fn install() {
        static INSTALLED: OnceLock<()> = OnceLock::new();
        INSTALLED.get_or_init(|| {
            std::panic::set_hook(Box::new(|info| {
                let tag = b"ZW-PANIC\0";
                let payload = format!("{info}\0");
                unsafe {
                    __android_log_write(
                        ANDROID_LOG_ERROR,
                        tag.as_ptr() as *const std::ffi::c_char,
                        payload.as_ptr() as *const std::ffi::c_char,
                    );
                }
            }));
        });
    }
}

use jni::JNIEnv;
#[cfg(target_os = "android")]
use jni::objects::JObject;
use jni::objects::{JClass, JString};
use jni::sys::{JNI_FALSE, JNI_TRUE, jboolean, jstring};
#[cfg(target_os = "android")]
use jni::sys::{jbyteArray, jfloat};

#[cfg(target_os = "android")]
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
#[cfg(target_os = "android")]
use std::sync::{Mutex, OnceLock};
#[cfg(target_os = "android")]
use zero_protocol::CompositorUiSurfaceInfo;
#[cfg(target_os = "android")]
use zero_protocol::IpcChannel;
#[cfg(target_os = "android")]
use zero_protocol::message::{
    FetchParams, FetchResponseParams, FramePublishMode, ImageDecodeParams, ImeEventParams, ImeEventType,
    IpcColorScheme, IpcMessage, IpcMessageKind, KeyboardEventParams, KeyboardEventType, LoadHtmlParams,
    MouseEventParams, MouseEventType, NavigateParams, ScrollEventParams, SetColorSchemeParams, SetViewportParams,
    TabNavigateRequestParams,
};

const NATIVE_VERSION: &str = "ZeroWeb Android M2";

/// IME commit 批次字节上限：防 IPC 载荷放大（Kotlin 输入视为不可信）。
#[cfg(any(target_os = "android", test))]
const MAX_PAGE_INPUT_BYTES: usize = 4_096;

#[cfg(target_os = "android")]
const ANDROID_COMPOSITOR_SURFACE_ID: u64 = 1;
#[cfg(any(target_os = "android", test))]
const MAX_COMPOSITOR_SURFACE_DIMENSION: u32 = 4_096;
#[cfg(target_os = "android")]
type AndroidCompositorTransport =
    zero_protocol::PipeTransport<std::os::unix::net::UnixStream, std::os::unix::net::UnixStream>;
#[cfg(target_os = "android")]
type AndroidRendererTransport =
    zero_protocol::PipeTransport<std::os::unix::net::UnixStream, std::os::unix::net::UnixStream>;
#[cfg(target_os = "android")]
static ANDROID_COMPOSITOR: OnceLock<Mutex<Option<AndroidCompositorTransport>>> = OnceLock::new();
#[cfg(target_os = "android")]
static ANDROID_RENDERER: OnceLock<Vec<Mutex<Option<AndroidRendererTransport>>>> = OnceLock::new();
/// 已合成的页面帧（原始 RGBA + 尺寸）：不再预拼 8 字节头，省一次整帧拷贝；
/// JNI 直拷 Bitmap / `nativeLatestPageFrame` 按需编码。
#[cfg(target_os = "android")]
struct AndroidPageFrame {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
}
#[cfg(target_os = "android")]
static ANDROID_PAGE_FRAME: OnceLock<Vec<Mutex<Option<AndroidPageFrame>>>> = OnceLock::new();
/// 每槽页面视口（CSS 宽、高、密度）：attach 时由宿主按真实 display 注入（M3 切片 5），
/// SetViewport/tap/滚动的坐标换算与其同源。宿主测试触达纯函数契约，cfg 放宽到 test。
#[cfg(any(target_os = "android", test))]
type PageViewport = (u32, u32, f32);
#[cfg(target_os = "android")]
static ANDROID_VIEWPORT: OnceLock<Vec<Mutex<Option<PageViewport>>>> = OnceLock::new();
#[cfg(target_os = "android")]
type AndroidPageMeta = (u64, u64, u64, f32);
#[cfg(target_os = "android")]
static ANDROID_PAGE_META: OnceLock<Vec<Mutex<Option<AndroidPageMeta>>>> = OnceLock::new();
#[cfg(target_os = "android")]
static ANDROID_SECURITY: OnceLock<Mutex<zero_security::SecurityContext>> = OnceLock::new();
#[cfg(target_os = "android")]
static ANDROID_NAVIGATION_EPOCH: AtomicU64 = AtomicU64::new(1);
/// 宿主上报的 prefers-color-scheme（P2：uimode 变化时 `nativeSetColorScheme` 写入，
/// attach 尾随发送与广播共用；默认 Light 与 renderer 初值一致）。
#[cfg(target_os = "android")]
static ANDROID_COLOR_SCHEME_DARK: AtomicBool = AtomicBool::new(false);

#[cfg(target_os = "android")]
fn android_compositor() -> &'static Mutex<Option<AndroidCompositorTransport>> {
    ANDROID_COMPOSITOR.get_or_init(|| Mutex::new(None))
}

/// RFC §6.3 槽位注册表：每个 renderer isolated Service slot 一个 transport 槽。
#[cfg(target_os = "android")]
fn android_renderer() -> &'static Vec<Mutex<Option<AndroidRendererTransport>>> {
    ANDROID_RENDERER.get_or_init(|| (0..facade::RENDERER_SLOT_COUNT).map(|_| Mutex::new(None)).collect())
}

/// 槽号越界视为未附着（防御 Kotlin 侧错传）。
#[cfg(target_os = "android")]
fn renderer_slot(slot: usize) -> Option<&'static Mutex<Option<AndroidRendererTransport>>> {
    android_renderer().get(slot)
}

#[cfg(target_os = "android")]
fn android_page_frame(slot: usize) -> Option<&'static Mutex<Option<AndroidPageFrame>>> {
    let frames =
        ANDROID_PAGE_FRAME.get_or_init(|| (0..facade::RENDERER_SLOT_COUNT).map(|_| Mutex::new(None)).collect());
    frames.get(slot)
}

/// 各槽最新页面帧的版本号（帧到达即递增）：Kotlin 轻量轮询此值判定新帧，
/// 变化才拉 nativeLatestPageFrame——替代固定延迟拉帧的窗口竞态，帧到达
/// 300ms 内上屏（2026-12-26 帧陈旧根治）。
#[cfg(target_os = "android")]
fn android_page_frame_version() -> &'static [std::sync::atomic::AtomicU64] {
    use std::sync::atomic::{AtomicU64, Ordering};
    static VERSION: std::sync::OnceLock<[AtomicU64; facade::RENDERER_SLOT_COUNT]> = std::sync::OnceLock::new();
    VERSION.get_or_init(|| std::array::from_fn(|_| AtomicU64::new(0)))
}

#[cfg(target_os = "android")]
fn bump_page_frame_version(slot: usize) {
    if let Some(version) = android_page_frame_version().get(slot) {
        version.fetch_add(1, std::sync::atomic::Ordering::Release);
    }
}

/// Kotlin 轮询入口：读槽帧版本号（帧到达即递增；越界槽返回 -1）。
#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_leizm_zeroweb_NativeBridge_nativePageFrameVersion(
    _env: JNIEnv,
    _class: JClass,
    slot: jni::sys::jint,
) -> jni::sys::jlong {
    match renderer_slot_id(slot) {
        Ok(id) => android_page_frame_version()
            .get(id as usize)
            .map(|version| version.load(std::sync::atomic::Ordering::Acquire))
            .unwrap_or(0) as jni::sys::jlong,
        Err(_) => -1,
    }
}

#[cfg(target_os = "android")]
fn android_page_meta(slot: usize) -> Option<&'static Mutex<Option<AndroidPageMeta>>> {
    let metas = ANDROID_PAGE_META.get_or_init(|| (0..facade::RENDERER_SLOT_COUNT).map(|_| Mutex::new(None)).collect());
    metas.get(slot)
}

#[cfg(target_os = "android")]
fn android_viewport(slot: usize) -> Option<&'static Mutex<Option<PageViewport>>> {
    let viewports =
        ANDROID_VIEWPORT.get_or_init(|| (0..facade::RENDERER_SLOT_COUNT).map(|_| Mutex::new(None)).collect());
    viewports.get(slot)
}

/// 清除槽的 transport 与视口注册（断连/逐出/关标签/attach 失败共用）：旧 renderer
/// Android 活跃 compositor surface 追踪（LRU 队列）：上限 3——活动槽 + 最近
/// 2 个供切换快速恢复；超限释放最旧 surface 帧缓存（compositor PSS 240MB
/// → 预期 ~110MB，2026-12-27 内存优化）。
#[cfg(target_os = "android")]
const ANDROID_SURFACE_KEEP: usize = 3;

#[cfg(target_os = "android")]
fn android_surface_tracker() -> &'static Mutex<std::collections::VecDeque<usize>> {
    static TRACKER: std::sync::OnceLock<Mutex<std::collections::VecDeque<usize>>> = std::sync::OnceLock::new();
    TRACKER.get_or_init(|| Mutex::new(std::collections::VecDeque::new()))
}

/// 活跃 surface 淘汰：超出保留上限时对最旧槽发送 Release（帧缓存/字体/挂起批
/// 全清）。被淘汰槽切回时会重建 surface 并重光栅（短暂延迟，Chrome tab 休眠
/// 同款语义）。淘汰发生在 navigate_renderer 的槽分配之后（每个使用中的槽都
/// 会登记），clear_renderer_slot（关闭/逐出）同步移除登记。
#[cfg(target_os = "android")]
fn trim_active_surfaces(keep_slot: usize) {
    let Ok(mut tracker) = android_surface_tracker().lock() else {
        return;
    };
    if let Some(pos) = tracker.iter().position(|&s| s == keep_slot) {
        tracker.remove(pos);
    }
    tracker.push_back(keep_slot);
    while tracker.len() > ANDROID_SURFACE_KEEP {
        let Some(oldest) = tracker.pop_front() else {
            break;
        };
        if oldest == keep_slot {
            // 队列异常收缩时保护当前槽（理论上到不了这里）
            tracker.push_front(oldest);
            break;
        }
        zw_host_log(&format!(
            "trim active surface {oldest} (over {ANDROID_SURFACE_KEEP} keep)"
        ));
        let _ = compositor_round(
            13,
            IpcMessageKind::ReleaseCompositorSurface {
                surface_id: oldest as u64,
            },
        );
    }
}

/// 收到 EOF 自行退出，其槽交由 Kotlin 重新 bind/attach。
#[cfg(target_os = "android")]
fn clear_renderer_slot(slot: usize) {
    if let Some(slot_lock) = renderer_slot(slot)
        && let Ok(mut slot_guard) = slot_lock.lock()
    {
        *slot_guard = None;
    }
    if let Some(viewport_lock) = android_viewport(slot)
        && let Ok(mut viewport_guard) = viewport_lock.lock()
    {
        *viewport_guard = None;
    }
    // 活跃 surface 登记同步移除（该槽可能已被 trim 淘汰过——幂等）
    if let Ok(mut tracker) = android_surface_tracker().lock() {
        tracker.retain(|&s| s != slot);
    }
    // LRU 逐出：通知 compositor 释放该槽 surface（帧缓冲/字体/挂起批全清）。
    // 否则被逐出 tab 的像素滞留 compositor 内存持续累积——10 标签基线
    // compositor PSS 153MB 的主要组成（2026-12-27 内存优化）。
    // 失败容忍（compositor 未起/瞬时断连）：下次逐出再试。
    let _ = compositor_round(
        13,
        IpcMessageKind::ReleaseCompositorSurface {
            surface_id: slot as u64,
        },
    );
}

#[cfg(target_os = "android")]
fn android_security() -> &'static Mutex<zero_security::SecurityContext> {
    ANDROID_SECURITY.get_or_init(|| Mutex::new(zero_security::SecurityContext::default()))
}

/// Satisfies winit's Android native-activity link contract.
///
/// ZeroWeb uses a Kotlin `Activity` rather than a manifest `NativeActivity`, so
/// Android never invokes this symbol. Keeping the anchor in the JNI cdylib lets
/// shared rendering dependencies compile without changing the host lifecycle.
#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "C" fn android_main() {}

fn is_known_role(role: &str) -> bool {
    matches!(role, "renderer" | "compositor" | "image-decoder")
}

// RFC §6.3：8 个预声明 isolated Service slots。slot 号由 Kotlin Service 类名
// （RendererService0-7）透传为 renderer_id，兼作 compositor 帧的 surface_id。
// attach 协议在 renderer-less 构建同样存在（需要拒绝越界槽并关 FD），故仅对宿主
// 非 android 构建豁免。
#[cfg(any(target_os = "android", test))]
fn renderer_slot_id(slot: jni::sys::jint) -> Result<u64, String> {
    u64::try_from(slot)
        .ok()
        .filter(|id| *id < 8)
        .ok_or_else(|| "renderer slot must be within 0-7".to_string())
}

/// Returns the native host version shown by the Android bootstrap screen.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_leizm_zeroweb_NativeBridge_nativeVersion(env: JNIEnv, _class: JClass) -> jstring {
    env.new_string(NATIVE_VERSION)
        .map_or(std::ptr::null_mut(), |value| value.into_raw())
}

/// Reports whether this Android host binary includes the real renderer role.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_leizm_zeroweb_NativeBridge_nativeRendererLinked(
    _env: JNIEnv,
    _class: JClass,
) -> jboolean {
    #[cfg(feature = "android-renderer")]
    {
        JNI_TRUE
    }
    #[cfg(not(feature = "android-renderer"))]
    {
        JNI_FALSE
    }
}

/// Loads the Android profile into the Rust-owned browser shell and returns its chrome snapshot.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_leizm_zeroweb_NativeBridge_nativeLoadProfile(
    mut env: JNIEnv,
    _class: JClass,
    root: JString,
) -> jstring {
    let result = env
        .get_string(&root)
        .map_err(|error| format!("read Android profile path failed: {error}"))
        .and_then(|root| facade::load_profile(root.to_str().map_err(|error| error.to_string())?));
    jni_string(&mut env, result)
}

/// Returns the current Rust-owned browser chrome snapshot.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_leizm_zeroweb_NativeBridge_nativeBrowserSnapshot(
    mut env: JNIEnv,
    _class: JClass,
) -> jstring {
    jni_string(&mut env, facade::snapshot())
}

/// Navigates the active tab and persists the browser profile.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_leizm_zeroweb_NativeBridge_nativeNavigate(
    mut env: JNIEnv,
    _class: JClass,
    url: JString,
) -> jboolean {
    env.get_string(&url)
        .map_err(|error| error.to_string())
        .and_then(|url| {
            let url = url.to_str().map_err(|error| error.to_string())?;
            // 地址栏输入经 facade 归一（裸词→搜索 URL 等）；renderer 装载必须用
            // 归一值——原始输入可能是裸词/相对串，渲染端网络栈无法抓取。
            let normalized = facade::navigate(url)?;
            #[cfg(target_os = "android")]
            navigate_renderer(&normalized)?;
            #[cfg(not(target_os = "android"))]
            let _ = normalized;
            Ok(())
        })
        .map_or(JNI_FALSE, |_| JNI_TRUE)
}

/// Creates a new tab and persists the browser profile.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_leizm_zeroweb_NativeBridge_nativeNewTab(_env: JNIEnv, _class: JClass) -> jboolean {
    facade::new_tab().map_or(JNI_FALSE, |_| JNI_TRUE)
}

/// Creates a new tab for one externally supplied HTTP(S) URL.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_leizm_zeroweb_NativeBridge_nativeNewTabWithUrl(
    mut env: JNIEnv,
    _class: JClass,
    url: JString,
) -> jboolean {
    env.get_string(&url)
        .map_err(|error| error.to_string())
        .and_then(|url| facade::new_tab_with_url(url.to_str().map_err(|error| error.to_string())?))
        .map_or(JNI_FALSE, |_| JNI_TRUE)
}

/// Closes one tab and persists the browser profile.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_leizm_zeroweb_NativeBridge_nativeCloseTab(
    _env: JNIEnv,
    _class: JClass,
    id: jni::sys::jlong,
) -> jboolean {
    let outcome = u64::try_from(id)
        .map_err(|_| "tab ID must be non-negative".to_string())
        .and_then(|tab_id| {
            // 回收该标签的渲染槽：transport 就地丢弃，旧 renderer 收到 EOF 自行退出
            let released = facade::tab_slot(tab_id)?;
            facade::close_tab(tab_id)?;
            #[cfg(target_os = "android")]
            zw_host_log(&format!("closeTab id={tab_id} released_slot={released:?}"));
            #[cfg(not(target_os = "android"))]
            let _ = released;
            #[cfg(target_os = "android")]
            if let Some(slot) = released {
                zw_host_log(&format!("clear_renderer_slot {slot} + release surface"));
                clear_renderer_slot(slot);
            }
            Ok(())
        });
    outcome.map_or(JNI_FALSE, |_| JNI_TRUE)
}

/// Selects the active tab and persists the browser profile.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_leizm_zeroweb_NativeBridge_nativeSelectTab(
    _env: JNIEnv,
    _class: JClass,
    id: jni::sys::jlong,
) -> jboolean {
    u64::try_from(id)
        .map_err(|_| "tab ID must be non-negative".to_string())
        .and_then(facade::select_tab)
        .map_or(JNI_FALSE, |_| JNI_TRUE)
}

/// Moves the active tab backward in its Rust-owned navigation history.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_leizm_zeroweb_NativeBridge_nativeGoBack(_env: JNIEnv, _class: JClass) -> jboolean {
    facade::go_back().map_or(
        JNI_FALSE,
        |did_navigate| if did_navigate { JNI_TRUE } else { JNI_FALSE },
    )
}

/// Moves the active tab forward in its Rust-owned navigation history.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_leizm_zeroweb_NativeBridge_nativeGoForward(_env: JNIEnv, _class: JClass) -> jboolean {
    facade::go_forward().map_or(
        JNI_FALSE,
        |did_navigate| if did_navigate { JNI_TRUE } else { JNI_FALSE },
    )
}

/// Reports whether the active tab can go back in its navigation history (R4a).
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_leizm_zeroweb_NativeBridge_nativeCanGoBack(_env: JNIEnv, _class: JClass) -> jboolean {
    facade::can_go_back().map_or(JNI_FALSE, |can| if can { JNI_TRUE } else { JNI_FALSE })
}

/// Reports whether the active tab can go forward in its navigation history (R4a).
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_leizm_zeroweb_NativeBridge_nativeCanGoForward(
    _env: JNIEnv,
    _class: JClass,
) -> jboolean {
    facade::can_go_forward().map_or(JNI_FALSE, |can| if can { JNI_TRUE } else { JNI_FALSE })
}

/// Reloads the active tab's current URL into the renderer without pushing a new
/// shell history entry (R4a 恢复装载口)：attach 补导航/断连恢复/撤销恢复共用——
/// 恢复场景的 URL 已是 shell 当前条目，重发导航只为 renderer 装载。
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_leizm_zeroweb_NativeBridge_nativeLoadActiveTab(
    _env: JNIEnv,
    _class: JClass,
) -> jboolean {
    let outcome = match facade::active_tab_url() {
        Ok(Some(url)) => {
            #[cfg(target_os = "android")]
            {
                navigate_renderer(&url)
            }
            #[cfg(not(target_os = "android"))]
            {
                let _ = url;
                Ok(())
            }
        }
        Ok(None) => Err("active tab has no URL".to_string()),
        Err(error) => Err(error),
    };
    outcome.map_or(JNI_FALSE, |_| JNI_TRUE)
}

/// Toggles the active page bookmark and persists the browser profile.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_leizm_zeroweb_NativeBridge_nativeToggleBookmark(
    _env: JNIEnv,
    _class: JClass,
) -> jboolean {
    facade::toggle_bookmark().map_or(JNI_FALSE, |_| JNI_TRUE)
}

/// Removes a bookmark identified by its HTTP(S) URL and persists the profile.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_leizm_zeroweb_NativeBridge_nativeRemoveBookmark(
    mut env: JNIEnv,
    _class: JClass,
    url: JString,
) -> jboolean {
    env.get_string(&url)
        .map_err(|error| error.to_string())
        .and_then(|url| facade::remove_bookmark(url.to_str().map_err(|error| error.to_string())?))
        .map_or(JNI_FALSE, |_| JNI_TRUE)
}

/// Clears all persisted history records.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_leizm_zeroweb_NativeBridge_nativeClearHistory(
    _env: JNIEnv,
    _class: JClass,
) -> jboolean {
    facade::clear_history().map_or(JNI_FALSE, |_| JNI_TRUE)
}

fn jni_string(env: &mut JNIEnv, result: Result<String, String>) -> jstring {
    let json = match result {
        Ok(snapshot) => snapshot,
        Err(error) => format!(r#"{{"error":{}}}"#, serde_json::to_string(&error).unwrap_or_default()),
    };
    env.new_string(json)
        .map_or(std::ptr::null_mut(), |value| value.into_raw())
}

/// Android 宿主进程取证日志（__android_log_write，tag ZW-HOST；app 主进程
/// stdout 不进 logcat，显式写入才能取证——2026-12-27 surface 释放排查引入）。
#[cfg(target_os = "android")]
pub(crate) fn zw_host_log(text: &str) {
    use std::os::raw::{c_char, c_int};
    #[link(name = "log")]
    unsafe extern "C" {
        fn __android_log_write(prio: c_int, tag: *const c_char, text: *const c_char) -> c_int;
    }
    let mut payload = text.as_bytes().to_vec();
    payload.push(0);
    let tag = b"ZW-HOST\0";
    unsafe {
        __android_log_write(4, tag.as_ptr() as *const c_char, payload.as_ptr() as *const c_char);
    }
}

/// Validates a Service role before its Android process reports itself ready.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_leizm_zeroweb_NativeBridge_nativeStartRole(
    mut env: JNIEnv,
    _class: JClass,
    role: JString,
) -> jboolean {
    let Ok(role) = env.get_string(&role) else {
        return JNI_FALSE;
    };

    if is_known_role(role.to_str().unwrap_or_default()) {
        JNI_TRUE
    } else {
        JNI_FALSE
    }
}

/// Starts an Android role with ownership of a detached socket FD.
///
/// All three roles run their shared Rust role loops. `slot` identifies the
/// predeclared renderer Service slot (RFC §6.3，0-7）；非 renderer 角色忽略该值。
#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_leizm_zeroweb_NativeBridge_nativeRunRole(
    mut env: JNIEnv,
    _class: JClass,
    role: JString,
    _slot: jni::sys::jint,
    fd: jni::sys::jint,
) -> jboolean {
    // 角色进程（renderer 等）首个 JNI 入口：panic=abort 的 rtabort 消息经
    // logcat 取证（2026-12-26 renderer SIGABRT 排查），幂等。
    panic_logcat::install();
    let Ok(role) = env.get_string(&role) else {
        close_android_fd(fd);
        return JNI_FALSE;
    };
    match role.to_str().ok() {
        #[cfg(feature = "android-renderer")]
        Some("renderer") => match renderer_slot_id(_slot) {
            Ok(renderer_id) => {
                // JS 开关（设置页）经 renderer 启动参数注入；变更后 renderer
                // 重启（断连重绑/杀进程重建）时生效。
                let js_enabled = facade::javascript_enabled_setting();
                std::thread::Builder::new()
                    .name("android-renderer".to_string())
                    .spawn(move || zero_renderer::run_android_role(renderer_id, fd, js_enabled))
                    .map_or(JNI_FALSE, |_| JNI_TRUE)
            }
            Err(_) => {
                close_android_fd(fd);
                JNI_FALSE
            }
        },
        Some("image-decoder") | Some("compositor") => {
            let Ok(mut transport) = zero_protocol::android_socket_transport_from_fd(fd) else {
                return JNI_FALSE;
            };
            let name = if role.to_str().ok() == Some("image-decoder") {
                "android-image-decoder"
            } else {
                "android-compositor"
            };
            std::thread::Builder::new()
                .name(name.to_string())
                .spawn(move || {
                    if name == "android-image-decoder" {
                        zero_image_decoder::run_role(&mut transport);
                    } else {
                        zero_compositor::run_role(&mut transport);
                    }
                })
                .map_or(JNI_FALSE, |_| JNI_TRUE)
        }
        _ => {
            close_android_fd(fd);
            JNI_FALSE
        }
    }
}

/// Attaches the browser-side endpoint for the compositor Service and registers
/// a long-lived UI surface. The compositor Service owns the peer endpoint.
#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_leizm_zeroweb_NativeBridge_nativeAttachCompositor(
    _env: JNIEnv,
    _class: JClass,
    fd: jni::sys::jint,
    width: jni::sys::jint,
    height: jni::sys::jint,
) -> jboolean {
    let Ok((width, height, _)) = compositor_pixel_len(width, height) else {
        close_android_fd(fd);
        return JNI_FALSE;
    };
    let Ok(mut transport) = zero_protocol::android_socket_transport_from_fd(fd) else {
        return JNI_FALSE;
    };
    let register = IpcMessage {
        id: 1,
        kind: IpcMessageKind::CompositorRegisterUiSurface(CompositorUiSurfaceInfo {
            surface_id: ANDROID_COMPOSITOR_SURFACE_ID,
            width,
            height,
        }),
    };
    if transport.send(register).is_err()
        || !matches!(
            transport.recv(),
            Ok(IpcMessage {
                id: 1,
                kind: IpcMessageKind::Ok
            })
        )
    {
        return JNI_FALSE;
    }
    let Ok(mut slot) = android_compositor().lock() else {
        return JNI_FALSE;
    };
    if slot.is_some() {
        return JNI_FALSE;
    }
    *slot = Some(transport);
    JNI_TRUE
}

/// Drops a stale compositor transport after the compositor Service process
/// died. Kotlin calls this from `onServiceDisconnected` so the restarted
/// Service's attach handshake is not rejected by the zombie slot entry.
/// Returns whether a transport was actually dropped.
#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_leizm_zeroweb_NativeBridge_nativeDetachCompositor(
    _env: JNIEnv,
    _class: JClass,
) -> jboolean {
    let Ok(mut slot) = android_compositor().lock() else {
        return JNI_FALSE;
    };
    let had_transport = slot.is_some();
    if had_transport {
        tracing::warn!("android compositor transport detached by host request");
    }
    *slot = None;
    if had_transport { JNI_TRUE } else { JNI_FALSE }
}

/// Attaches the browser-side renderer endpoint and starts forwarding renderer
/// compositor frames through the already attached compositor Service channel.
/// The page viewport (CSS width/height + density) is injected by the host from
/// the real display metrics (M3 切片 5) and becomes the slot's SetViewport.
#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_leizm_zeroweb_NativeBridge_nativeAttachRenderer(
    _env: JNIEnv,
    _class: JClass,
    slot: jni::sys::jint,
    fd: jni::sys::jint,
    width: jni::sys::jint,
    height: jni::sys::jint,
    density: jfloat,
) -> jboolean {
    use std::os::unix::io::FromRawFd;

    let Ok(viewport) = validate_page_viewport(width, height, density).map_err(|_| {
        close_android_fd(fd);
    }) else {
        return JNI_FALSE;
    };
    let Ok(slot) = renderer_slot_id(slot).map(|id| id as usize).map_err(|_| {
        close_android_fd(fd);
    }) else {
        return JNI_FALSE;
    };
    let Some(slot_lock) = renderer_slot(slot) else {
        close_android_fd(fd);
        return JNI_FALSE;
    };
    if fd < 0 {
        return JNI_FALSE;
    }
    let stream = unsafe { std::os::unix::net::UnixStream::from_raw_fd(fd) };
    let Ok(reader) = stream.try_clone() else {
        return JNI_FALSE;
    };
    let Ok(writer) = stream.try_clone() else {
        return JNI_FALSE;
    };
    let Ok(mut slot_guard) = slot_lock.lock() else {
        return JNI_FALSE;
    };
    if slot_guard.is_some() {
        return JNI_FALSE;
    }
    *slot_guard = Some(zero_protocol::PipeTransport::new(stream, writer));
    drop(slot_guard);

    if std::thread::Builder::new()
        .name(format!("android-renderer-frames-{slot}"))
        .spawn(move || {
            let mut inbound = zero_protocol::PipeTransport::new(reader, std::io::sink());
            while let Ok(message) = inbound.recv() {
                match message.kind {
                    IpcMessageKind::CompositorFrame {
                        surface_id,
                        navigation_epoch,
                        frame_id,
                        paint,
                    } => {
                        let _ = forward_renderer_frame(surface_id, navigation_epoch, frame_id, *paint);
                    }
                    IpcMessageKind::FetchRequest(params) => {
                        let _ = proxy_renderer_fetch(slot, params);
                    }
                    IpcMessageKind::ImagePayloadBatch {
                        // P100 返修（F1）：compositor 模式帧载荷置空、像素经批
                        // 先行到达，原 `_ => {}` 会静默丢批——Android 同为
                        // Compositor 发布模式，丢批即超限页全部图片空白。
                        surface_id: Some(surface_id),
                        navigation_epoch,
                        payloads,
                    } => {
                        let _ = forward_renderer_image_batch(surface_id, navigation_epoch, payloads);
                    }
                    IpcMessageKind::TitleChanged(title) => {
                        // 多 tab 帧路由：TitleChanged 按「来源槽→tab」路由（slot_tenants
                        // 反查）——路由到活动 tab 会在多 tab 并发装载时串扰 title 与
                        // history（2026-12-27 荣耀真机取证：example.com tab 的 title
                        // 被新闻 tab 覆盖，架构级修复）。
                        let _ = facade::page_loaded_for_slot(slot, &title);
                    }
                    IpcMessageKind::NavigationCommitted(params) => {
                        // 刀㊼：渲染端自导航提交同步——链接点击/脚本跳转的 http(s)
                        // 导航由 renderer 自载（navigate_with 仅对 zero:// 发
                        // TabNavigateRequest），shell 完全不知情 → 地址栏/会话历史
                        // 停滞在旧页（morning.work 真机实报；桌面 78c64f81d 同款
                        // 问题的 Android 面）。幂等：URL 未变由 shell 层跳过。
                        let _ = facade::page_navigated_for_slot(slot, &params.url);
                    }
                    IpcMessageKind::TabNavigateRequest(params) => {
                        // 渲染端转交的导航（zero:// 内部页 GET，如欢迎页瓦片）：
                        // 走地址栏同款管线（facade 记账 + renderer 装载），作用于活动标签。
                        // facade 失败静默忽略（页面停留原状）；带 body 的请求渲染端不会
                        // 转交，防御性跳过。装载用归一后 URL（facade 返回值）。
                        tracing::info!(url = %params.url, "android renderer tab navigate request");
                        if params.body.is_none()
                            && let Ok(normalized) = facade::navigate(&params.url)
                        {
                            if let Err(error) = navigate_renderer(&normalized) {
                                tracing::warn!("android tab navigate request failed: {error}");
                            }
                        }
                    }
                    _ => {}
                }
            }
            // renderer 进程死亡/断连：清除该槽僵尸 transport 与视口注册，允许
            // Kotlin 重新走 attach 协议（renderer slot 恢复，M3 切片 1）。
            clear_renderer_slot(slot);
            tracing::warn!("android renderer transport detached: slot {slot}");
        })
        .is_err()
    {
        clear_renderer_slot(slot);
        return JNI_FALSE;
    }

    let handshake = send_renderer_to_slot(slot, IpcMessageKind::SetViewport(SetViewportParams {
        width: viewport.0,
        height: viewport.1,
        device_scale_factor: viewport.2,
    }))
    .and_then(|_| {
        send_renderer_to_slot(slot, IpcMessageKind::SetFramePublishMode(FramePublishMode::Compositor))
    })
    .and_then(|_| {
        send_renderer_to_slot(slot, IpcMessageKind::LoadHtml(LoadHtmlParams {
            html: "<html><body style='margin:0;background:#0c2238;color:white'><h1>ZeroWeb Android renderer</h1><p>renderer → compositor → Compose</p></body></html>".to_string(),
            css: None,
            url: Some("zero://android-renderer-smoke".to_string()),
            navigation_epoch: 1,
        }))
    })
    // 尾随发送当前颜色方案（桌面 attach_tab_renderer_tail_sends_current_color_scheme
    // 同语义：新 renderer 进程拿到宿主最新 prefers-color-scheme 再等导航）
    .and_then(|_| {
        send_renderer_to_slot(
            slot,
            IpcMessageKind::SetColorScheme(SetColorSchemeParams {
                scheme: current_color_scheme(),
            }),
        )
    });
    // 握手失败说明刚 attach 的 transport 已不可用：清除避免僵尸槽位。
    if handshake.is_err() {
        clear_renderer_slot(slot);
        return JNI_FALSE;
    }
    // 视口注册与 attach 同生命周期（SetViewport 已被 renderer 接受）
    if let Some(viewport_lock) = android_viewport(slot)
        && let Ok(mut viewport_guard) = viewport_lock.lock()
    {
        *viewport_guard = Some(viewport);
    }
    JNI_TRUE
}

/// Updates the attached renderer slot's page viewport (CSS size + density).
/// Kotlin calls this after Compose measures the visible page content box so the
/// rendered frame aspect matches the on-screen area instead of the full display
/// (full-display height left the bottom bar's height of page content clipped at
/// max scroll). Triggers a renderer layout rerun; frames keep the same epoch.
#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_leizm_zeroweb_NativeBridge_nativeSetViewport(
    _env: JNIEnv,
    _class: JClass,
    slot: jni::sys::jint,
    width: jni::sys::jint,
    height: jni::sys::jint,
    density: jfloat,
) -> jboolean {
    let Ok(viewport) = validate_page_viewport(width, height, density) else {
        return JNI_FALSE;
    };
    let Ok(slot) = renderer_slot_id(slot).map(|id| id as usize) else {
        return JNI_FALSE;
    };
    if send_renderer_to_slot(
        slot,
        IpcMessageKind::SetViewport(SetViewportParams {
            width: viewport.0,
            height: viewport.1,
            device_scale_factor: viewport.2,
        }),
    )
    .is_err()
    {
        return JNI_FALSE;
    }
    if let Some(viewport_lock) = android_viewport(slot)
        && let Ok(mut viewport_guard) = viewport_lock.lock()
    {
        *viewport_guard = Some(viewport);
    }
    JNI_TRUE
}

/// Reports whether a renderer transport is currently attached on the slot.
/// Kotlin 在导航失败/快照驱动绑槽时据此判断（renderer-less 构建恒为 false）。
#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_leizm_zeroweb_NativeBridge_nativeIsRendererAttached(
    _env: JNIEnv,
    _class: JClass,
    slot: jni::sys::jint,
) -> jboolean {
    let Ok(slot) = renderer_slot_id(slot).map(|id| id as usize) else {
        return JNI_FALSE;
    };
    let Some(slot_lock) = renderer_slot(slot) else {
        return JNI_FALSE;
    };
    let Ok(slot_guard) = slot_lock.lock() else {
        return JNI_FALSE;
    };
    if slot_guard.is_some() { JNI_TRUE } else { JNI_FALSE }
}

/// Returns the latest renderer page frame of the slot after compositor
/// rasterization. Payload: 8-byte little-endian (width, height) header + RGBA.
#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_leizm_zeroweb_NativeBridge_nativeLatestPageFrame(
    env: JNIEnv,
    _class: JClass,
    slot: jni::sys::jint,
) -> jbyteArray {
    let Ok(slot) = renderer_slot_id(slot).map(|id| id as usize) else {
        return std::ptr::null_mut();
    };
    let Some(frame_lock) = android_page_frame(slot) else {
        return std::ptr::null_mut();
    };
    let Ok(frame) = frame_lock.lock() else {
        return std::ptr::null_mut();
    };
    frame
        .as_ref()
        .map(|frame| encode_page_frame(frame.width, frame.height, &frame.rgba))
        .and_then(|encoded| env.byte_array_from_slice(&encoded).ok())
        .map_or(std::ptr::null_mut(), |frame| frame.into_raw())
}

/// 最新页面帧尺寸打包值：`(width << 32) | height`；无帧返回 -1。
/// Kotlin 先取尺寸分配 Bitmap，再 `nativeCopyPageFrameToBitmap` 直拷像素
/// （取代 byte[] 中转 + `copyPixelsFromBuffer` 的两次 8MB 拷贝）。
#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_leizm_zeroweb_NativeBridge_nativePageFrameSize(
    _env: JNIEnv,
    _class: JClass,
    slot: jni::sys::jint,
) -> jni::sys::jlong {
    let Ok(slot) = renderer_slot_id(slot).map(|id| id as usize) else {
        return -1;
    };
    let Some(frame_lock) = android_page_frame(slot) else {
        return -1;
    };
    let Ok(frame) = frame_lock.lock() else {
        return -1;
    };
    match frame.as_ref() {
        Some(frame) => ((i64::from(frame.width)) << 32) | i64::from(frame.height),
        None => -1,
    }
}

#[cfg(target_os = "android")]
#[repr(C)]
struct AndroidBitmapInfoFfi {
    width: u32,
    height: u32,
    stride: u32,
    format: i32,
    flags: u32,
}

#[cfg(target_os = "android")]
#[link(name = "jnigraphics")]
unsafe extern "C" {
    fn AndroidBitmap_getInfo(
        env: *mut jni::sys::JNIEnv,
        jbitmap: jni::sys::jobject,
        info: *mut AndroidBitmapInfoFfi,
    ) -> i32;
    fn AndroidBitmap_lockPixels(
        env: *mut jni::sys::JNIEnv,
        jbitmap: jni::sys::jobject,
        addr: *mut *mut std::ffi::c_void,
    ) -> i32;
    fn AndroidBitmap_unlockPixels(env: *mut jni::sys::JNIEnv, jbitmap: jni::sys::jobject) -> i32;
}

/// 把槽最新帧 RGBA 直接拷入已分配的同尺寸 ARGB_8888 Bitmap（jnigraphics）。
/// 返回 true 表示拷入成功；尺寸/格式不符或锁失败返回 false。
#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_leizm_zeroweb_NativeBridge_nativeCopyPageFrameToBitmap(
    env: JNIEnv,
    _class: JClass,
    slot: jni::sys::jint,
    bitmap: JObject,
) -> jboolean {
    const ANDROID_BITMAP_FORMAT_RGBA_8888: i32 = 1;
    let Ok(slot) = renderer_slot_id(slot).map(|id| id as usize) else {
        return JNI_FALSE;
    };
    let Some(frame_lock) = android_page_frame(slot) else {
        return JNI_FALSE;
    };
    let Ok(frame) = frame_lock.lock() else {
        return JNI_FALSE;
    };
    let Some(frame) = frame.as_ref() else {
        return JNI_FALSE;
    };
    let raw_env = env.get_raw();
    let raw_bitmap = bitmap.as_raw();
    let mut info = AndroidBitmapInfoFfi {
        width: 0,
        height: 0,
        stride: 0,
        format: 0,
        flags: 0,
    };
    // SAFETY: raw_env/raw_bitmap 来自当前 JNI 调用参数；info 为本地可变结构。
    let rc = unsafe { AndroidBitmap_getInfo(raw_env, raw_bitmap, &mut info) };
    if rc != 0
        || info.width != frame.width
        || info.height != frame.height
        || info.format != ANDROID_BITMAP_FORMAT_RGBA_8888
        || info.stride < frame.width.saturating_mul(4)
    {
        return JNI_FALSE;
    }
    let mut addr: *mut std::ffi::c_void = std::ptr::null_mut();
    // SAFETY: 同上；成功时 addr 指向 Bitmap 像素区，直到 unlockPixels。
    let rc = unsafe { AndroidBitmap_lockPixels(raw_env, raw_bitmap, &mut addr) };
    if rc != 0 || addr.is_null() {
        return JNI_FALSE;
    }
    let row_bytes = frame.width as usize * 4;
    let stride = info.stride as usize;
    let height = frame.height as usize;
    // SAFETY: 校验过 Bitmap 尺寸/格式/stride ≥ width*4，RGBA 长度由 page_frame_dims 保证。
    unsafe {
        let dst = addr as *mut u8;
        for y in 0..height {
            std::ptr::copy_nonoverlapping(frame.rgba.as_ptr().add(y * row_bytes), dst.add(y * stride), row_bytes);
        }
        AndroidBitmap_unlockPixels(raw_env, raw_bitmap);
    }
    JNI_TRUE
}

/// 解出合成器帧像素：内联 `rgba` 直接使用；`shm_name`（Android 默认路径）读文件。
/// 返回前校验尺寸与载荷长度（compositor 为独立进程，输出不可信）。
#[cfg(target_os = "android")]
fn resolve_page_frame_pixels(
    width: u32,
    height: u32,
    rgba: Vec<u8>,
    shm_name: Option<String>,
    gpu_image: Option<zero_protocol::GpuSharedImageDescriptor>,
) -> Result<(u32, u32, Vec<u8>), String> {
    let pixels = zero_protocol::resolve_compositor_frame_rgba(width, height, rgba, shm_name, gpu_image)
        .map_err(|error| error.to_string())?;
    let (frame_width, frame_height) = page_frame_dims(width, height, pixels.len())?;
    Ok((frame_width, frame_height, pixels))
}

#[cfg(target_os = "android")]
fn navigate_renderer(url: &str) -> Result<(), String> {
    tracing::info!(url, "android navigate_renderer dispatch");
    let epoch = ANDROID_NAVIGATION_EPOCH
        .fetch_add(1, Ordering::Relaxed)
        .saturating_add(1);
    android_security()
        .lock()
        .map_err(|_| "Android security context lock poisoned".to_string())?
        .set_page_origin(url);
    // 活动标签的渲染槽：无槽则按 LRU 分配；被逐出的旧租户 transport 立即丢弃
    // （旧 renderer 收到 EOF 自行退出，其槽交由 Kotlin 重新 bind）。
    let (slot, evicted) = facade::assign_active_tab_slot()?;
    if evicted.is_some() {
        clear_renderer_slot(slot);
    }
    // 活跃 surface 上限淘汰：保 3 个（活动+最近 2），超出释放最旧帧缓存
    // （2026-12-27 内存优化——compositor 多 surface 帧缓冲累积治理）。
    trim_active_surfaces(slot);
    if !renderer_attached(slot) {
        return Err(format!("renderer slot {slot} is not attached"));
    }
    // zero:// 内部页（R3）：renderer 网络栈无 zero:// 处理（fetch builder error），
    // 由 browser 本地生成欢迎页 HTML 经 LoadHtml 装载——桌面 load_local_tab_url
    // 分派语义（地址栏 zero://newtab 与渲染端 TabNavigateRequest 转交共用此口）。
    if let Some(html) = facade::internal_page_html(url)? {
        return send_renderer_to_slot(
            slot,
            IpcMessageKind::LoadHtml(LoadHtmlParams {
                html,
                css: None,
                url: Some(url.to_string()),
                navigation_epoch: epoch,
            }),
        );
    }
    send_renderer_to_slot(
        slot,
        IpcMessageKind::Navigate(NavigateParams {
            url: url.to_string(),
            referrer: None,
            navigation_epoch: epoch,
        }),
    )
}

/// 宿主上报 prefers-color-scheme 并广播到所有已附着 renderer 槽（P2：uimode
/// 变化时 Kotlin 调用；桌面 tab_manager.set_color_scheme 的 Android 对应面）。
#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_leizm_zeroweb_NativeBridge_nativeSetColorScheme(
    _env: JNIEnv,
    _class: JClass,
    dark: jboolean,
) -> jboolean {
    ANDROID_COLOR_SCHEME_DARK.store(dark == JNI_TRUE, Ordering::Relaxed);
    broadcast_color_scheme();
    JNI_TRUE
}

#[cfg(target_os = "android")]
fn current_color_scheme() -> IpcColorScheme {
    if ANDROID_COLOR_SCHEME_DARK.load(Ordering::Relaxed) {
        IpcColorScheme::Dark
    } else {
        IpcColorScheme::Light
    }
}

/// 广播当前颜色方案到所有已附着槽（多进程 backend set_color_scheme 的广播语义）。
/// 单槽发送失败不阻断其余槽：transport 已坏的槽由其 reader 线程按 EOF 清理。
#[cfg(target_os = "android")]
fn broadcast_color_scheme() {
    let params = SetColorSchemeParams {
        scheme: current_color_scheme(),
    };
    for slot in 0..facade::RENDERER_SLOT_COUNT {
        if renderer_attached(slot)
            && send_renderer_to_slot(slot, IpcMessageKind::SetColorScheme(params.clone())).is_err()
        {
            tracing::warn!("android color scheme broadcast failed on slot {slot}");
        }
    }
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_leizm_zeroweb_NativeBridge_nativeScroll(
    _env: JNIEnv,
    _class: JClass,
    delta_y: jfloat,
) -> jboolean {
    if !delta_y.is_finite() || delta_y.abs() > 4_096.0 {
        return JNI_FALSE;
    }
    // 滚动作用于活动标签的渲染槽；命中光标取该槽视口中心（attach 注入的真实尺寸）
    let Ok(Some(active_slot)) = facade::active_tab_slot() else {
        return JNI_FALSE;
    };
    let Some((cursor_x, cursor_y)) = android_viewport(active_slot)
        .and_then(|viewport_lock| viewport_lock.lock().ok())
        .and_then(|viewport_guard| {
            viewport_guard
                .as_ref()
                .map(|(width, height, _)| (*width as f32 / 2.0, *height as f32 / 2.0))
        })
    else {
        return JNI_FALSE;
    };
    if send_renderer_to_slot(
        active_slot,
        IpcMessageKind::ScrollEvent(ScrollEventParams {
            delta_x: 0.0,
            delta_y,
            cursor_x,
            cursor_y,
        }),
    )
    .is_err()
    {
        return JNI_FALSE;
    }
    compositor_scroll(active_slot, delta_y).map_or(JNI_FALSE, |_| JNI_TRUE)
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_leizm_zeroweb_NativeBridge_nativePageTap(
    _env: JNIEnv,
    _class: JClass,
    norm_x: jfloat,
    norm_y: jfloat,
) -> jboolean {
    let Ok(Some(active_slot)) = facade::active_tab_slot() else {
        return JNI_FALSE;
    };
    // Kotlin 输入视为不可信：归一化坐标先过纯函数校验（宿主测试覆盖契约），
    // 并按该槽 attach 时注入的真实视口映射为 CSS 坐标。
    let Some((x, y, _density)) = android_viewport(active_slot)
        .and_then(|viewport_lock| viewport_lock.lock().ok())
        .and_then(|viewport_guard| match viewport_guard.as_ref() {
            Some((width, height, density)) => {
                tap_viewport_point(norm_x, norm_y, *width, *height).map(|(x, y)| (x, y, *density))
            }
            None => None,
        })
    else {
        return JNI_FALSE;
    };
    // 刀㊼（2026-12-27）：滚动由 compositor 承担（renderer 布局始终未滚动），点击
    // 须补偿滚动偏移才是文档坐标——否则页面滚动后点击永远命中 scroll_y 上方的
    // 内容（滚动页面点链接无反应的根因之一）。meta.scroll_y 为 CSS px（滚动链路
    // 已统一单位），直接相加。
    let scroll_css = android_page_meta(active_slot)
        .and_then(|meta_lock| meta_lock.lock().ok())
        .and_then(|meta| meta.as_ref().map(|(_, _, _, scroll_y)| *scroll_y))
        .unwrap_or(0.0);
    // 预览点击 → 文档坐标的 DOM click（renderer 复用桌面 hit-test/focus/表单语义）
    send_renderer_to_slot(
        active_slot,
        IpcMessageKind::MouseEvent(MouseEventParams {
            x,
            y: y + scroll_css,
            button: 0,
            event_type: MouseEventType::Click,
        }),
    )
    .map_or(JNI_FALSE, |_| JNI_TRUE)
}

/// Commits IME text (Android `commitText`) on the active tab's renderer slot
/// through the same `ImeEvent::Commit` path the desktop browser uses
/// (compositionend + 一次编辑批次，CJK 输入的主通路)。
#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_leizm_zeroweb_NativeBridge_nativePageText(
    mut env: JNIEnv,
    _class: JClass,
    text: JString,
) -> jboolean {
    let Ok(text) = env.get_string(&text) else {
        return JNI_FALSE;
    };
    let Ok(text) = validate_page_input_text(text.to_str().unwrap_or_default()) else {
        return JNI_FALSE;
    };
    let Ok(Some(active_slot)) = facade::active_tab_slot() else {
        return JNI_FALSE;
    };
    send_renderer_to_slot(
        active_slot,
        IpcMessageKind::ImeEvent(ImeEventParams {
            event_type: ImeEventType::Commit,
            text: text.to_string(),
            cursor_start: None,
            cursor_end: None,
        }),
    )
    .map_or(JNI_FALSE, |_| JNI_TRUE)
}

/// Forwards a whitelisted special key as keydown+keyup on the active slot
/// (renderer 侧 keydown 默认动作：Backspace 删除、Enter 提交表单/换行)。
#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_leizm_zeroweb_NativeBridge_nativePageKey(
    mut env: JNIEnv,
    _class: JClass,
    key: JString,
) -> jboolean {
    let Ok(key) = env.get_string(&key) else {
        return JNI_FALSE;
    };
    let Ok(key) = validate_page_key(key.to_str().unwrap_or_default()) else {
        return JNI_FALSE;
    };
    let Ok(Some(active_slot)) = facade::active_tab_slot() else {
        return JNI_FALSE;
    };
    for event_type in [KeyboardEventType::Down, KeyboardEventType::Up] {
        if send_renderer_to_slot(
            active_slot,
            IpcMessageKind::KeyboardEvent(KeyboardEventParams {
                key: key.to_string(),
                code: key.to_string(),
                // 白名单特殊键（Backspace/Enter 等）无字符产出；文本经 Ime Commit 通道。
                text: None,
                ctrl: false,
                shift: false,
                alt: false,
                meta: false,
                event_type,
            }),
        )
        .is_err()
        {
            return JNI_FALSE;
        }
    }
    JNI_TRUE
}

/// tap 归一化坐标（预览显示区内 0..=1）→ 页面视口 CSS 坐标。非有限值或越界拒绝。
#[cfg(any(target_os = "android", test))]
fn tap_viewport_point(norm_x: f32, norm_y: f32, viewport_width: u32, viewport_height: u32) -> Option<(f32, f32)> {
    for value in [norm_x, norm_y] {
        if !value.is_finite() || !(0.0..=1.0).contains(&value) {
            return None;
        }
    }
    Some((norm_x * viewport_width as f32, norm_y * viewport_height as f32))
}

/// 页面视口契约：CSS 尺寸复用 compositor 画布边界（非零、≤4096），密度有限且在 (0, 8]。
/// Kotlin 输入视为不可信（RFC §IF-002）。
#[cfg(any(target_os = "android", test))]
fn validate_page_viewport(width: jni::sys::jint, height: jni::sys::jint, density: f32) -> Result<PageViewport, String> {
    let (width, height, _) = validate_compositor_dimensions(width, height)?;
    if !density.is_finite() || density <= 0.0 || density > 8.0 {
        return Err("page viewport density is outside Android bounds".to_string());
    }
    Ok((width, height, density))
}

/// 页面输入文本契约：非空且 ≤4096 字节（IME commit 批次，对应 winit Commit 路径）。
#[cfg(any(target_os = "android", test))]
fn validate_page_input_text(text: &str) -> Result<&str, String> {
    if text.is_empty() || text.len() > MAX_PAGE_INPUT_BYTES {
        return Err("page input text must be between 1 and 4096 bytes".to_string());
    }
    Ok(text)
}

/// 键盘特殊键白名单：默认动作可观察的键（删除/提交）才透传，可打印字符走 IME Commit。
#[cfg(any(target_os = "android", test))]
fn validate_page_key(key: &str) -> Result<&str, String> {
    match key {
        "Backspace" | "Enter" => Ok(key),
        _ => Err("page key is not supported".to_string()),
    }
}

/// 下载文件名推导（FR-006）：优先 Content-Disposition 的 `filename=`，其次 URL 路径
/// 末段，兜底 "download"。服务端输入视为不可信——剥离路径分隔符/通配符/控制符，
/// 空名与全点名兜底，截断至 100 字符（字符边界安全）。
#[cfg(any(target_os = "android", test))]
fn derive_download_filename(content_disposition: Option<&str>, url: &str) -> String {
    const FALLBACK: &str = "download";
    let sanitize = |name: &str| -> Option<String> {
        let cleaned: String = name
            .trim()
            .trim_matches('"')
            .chars()
            .filter(|c| !c.is_control() && !matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|'))
            .collect();
        let trimmed = cleaned.trim();
        if trimmed.is_empty() || trimmed.chars().all(|c| c == '.') {
            None
        } else {
            Some(trimmed.chars().take(100).collect())
        }
    };
    if let Some(disposition) = content_disposition
        && let Some(name) = disposition
            .split(';')
            .map(str::trim)
            .find_map(|part| part.strip_prefix("filename="))
        && let Some(name) = sanitize(name)
    {
        return name;
    }
    let path = url.split(['?', '#']).next().unwrap_or("");
    sanitize(path.rsplit('/').next().unwrap_or("")).unwrap_or_else(|| FALLBACK.to_string())
}

/// HTTP 头大小写不敏感取值。
#[cfg(any(target_os = "android", test))]
fn header_value<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
    headers
        .iter()
        .find(|(key, _)| key.eq_ignore_ascii_case(name))
        .map(|(_, value)| value.as_str())
}

/// 合成帧契约：尺寸有界且 RGBA 载荷与声明的 w×h×4 自洽（compositor 独立进程，输出不可信）。
#[cfg(any(target_os = "android", test))]
fn page_frame_dims(width: u32, height: u32, rgba_len: usize) -> Result<(u32, u32), String> {
    if width == 0
        || height == 0
        || width > MAX_COMPOSITOR_SURFACE_DIMENSION
        || height > MAX_COMPOSITOR_SURFACE_DIMENSION
    {
        return Err("page frame dimensions are outside Android bounds".to_string());
    }
    let expected = usize::try_from(width)
        .unwrap_or(usize::MAX)
        .saturating_mul(usize::try_from(height).unwrap_or(usize::MAX))
        .saturating_mul(4);
    if rgba_len != expected {
        return Err("page frame RGBA payload does not match its dimensions".to_string());
    }
    Ok((width, height))
}

/// 帧出槽 JNI 载荷：8 字节小端 (w, h) 头 + RGBA——Kotlin 解码随 attach 注入的真实
/// 视口尺寸走，不再依赖编译期常量。
#[cfg(any(target_os = "android", test))]
fn encode_page_frame(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    let mut payload = Vec::with_capacity(8 + rgba.len());
    payload.extend_from_slice(&width.to_le_bytes());
    payload.extend_from_slice(&height.to_le_bytes());
    payload.extend_from_slice(rgba);
    payload
}

/// Reports the active tab slot's current scroll offset (host-driven page scroll,
/// compositor `CompositorSetScroll` 同源状态)。页首（≤0）时宿主才允许下拉刷新。
#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_leizm_zeroweb_NativeBridge_nativePageScrollY(_env: JNIEnv, _class: JClass) -> jfloat {
    facade::active_tab_slot()
        .ok()
        .flatten()
        .and_then(|slot| android_page_meta(slot))
        .and_then(|meta_lock| meta_lock.lock().ok())
        .and_then(|meta| meta.as_ref().map(|(_, _, _, scroll_y)| *scroll_y))
        .unwrap_or(0.0)
}

#[cfg(target_os = "android")]
fn compositor_scroll(slot: usize, delta_y: f32) -> Result<(), String> {
    // 刀㊼（2026-12-27）：meta 锁只在读改时持有——此前 guard 活到函数尾，跨越两次
    // 阻塞 compositor 往返（重光栅一次可达数百 ms），UI 线程的 nativePageScrollY
    // 读同一把锁被卡 → ANR（真机 "ZeroWeb isn't responding" 实证）。
    // 单位语义：delta_y 为设备像素（Compose 指针增量），scroll 链路统一 CSS px
    // （compositor 钳制 max_y=paint.doc−vp 为 CSS；paint_for_viewport 除 scale）
    // ——按 attach 密度折算。此前发设备像素，CSS 钳制提前触发=「滚不到底还有
    // 一大截」（morning.work 真机实报）。
    let density = android_viewport(slot)
        .and_then(|viewport_lock| viewport_lock.lock().ok())
        .and_then(|viewport| viewport.as_ref().map(|(_, _, density)| *density))
        .unwrap_or(1.0)
        .max(0.1);
    let (surface_id, navigation_epoch, frame_id, scroll_y) = {
        let Some(meta_lock) = android_page_meta(slot) else {
            return Err("renderer slot is out of range".to_string());
        };
        let mut meta = meta_lock
            .lock()
            .map_err(|_| "Android page metadata lock poisoned".to_string())?;
        let (surface_id, navigation_epoch, frame_id, scroll_y) = meta
            .as_mut()
            .ok_or_else(|| "Android page frame is not ready".to_string())?;
        *scroll_y = (*scroll_y + delta_y / density).max(0.0);
        (*surface_id, *navigation_epoch, *frame_id, *scroll_y)
    };
    compositor_round(
        12,
        IpcMessageKind::CompositorSetScroll {
            surface_id,
            scroll_x: 0.0,
            scroll_y,
        },
    )
    .and_then(|message| match message.kind {
        IpcMessageKind::Ok => Ok(()),
        _ => Err("Android compositor rejected scroll".to_string()),
    })?;
    let frame = match compositor_round(
        13,
        IpcMessageKind::GetCompositorFrame {
            surface_id,
            navigation_epoch,
            frame_id,
        },
    )? {
        IpcMessage {
            id: 13,
            kind:
                IpcMessageKind::CompositorFrameData {
                    width,
                    height,
                    rgba,
                    shm_name,
                    gpu_image,
                    scroll_y: applied_scroll_y,
                    ..
                },
        } => {
            // 刀㊼（2026-12-27）：meta 镜像合成器实际应用的滚动值（钳制/合并后的
            // 权威值，CSS px）。此前 meta 无限累积——滚到底后继续下滑的超额增量
            // 堆积在 meta 里，上滑需先「烧掉」积压才见动（morning.work 真机实报：
            // 下滑卡住后上滑隔几秒才响应）。
            if let Some(meta_lock) = android_page_meta(slot)
                && let Ok(mut meta) = meta_lock.lock()
                && let Some((_, _, _, scroll)) = meta.as_mut()
            {
                *scroll = applied_scroll_y;
            }
            let (frame_width, frame_height, pixels) =
                resolve_page_frame_pixels(width, height, rgba, shm_name, gpu_image)?;
            AndroidPageFrame {
                width: frame_width,
                height: frame_height,
                rgba: pixels,
            }
        }
        _ => return Err("Android compositor returned no scrolled frame".to_string()),
    };
    let Some(frame_lock) = android_page_frame(slot) else {
        return Err("renderer slot is out of range".to_string());
    };
    *frame_lock
        .lock()
        .map_err(|_| "Android page frame lock poisoned".to_string())? = Some(frame);
    Ok(())
}

#[cfg(target_os = "android")]
fn proxy_renderer_fetch(slot: usize, params: FetchParams) -> Result<(), String> {
    const MAX_RESPONSE_BYTES: usize = 64 * 1024 * 1024;
    let resource_type = params
        .headers
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case("x-zero-resource-type"))
        .map(|(_, value)| value.clone())
        .unwrap_or_else(|| "document".to_string());
    let url = match android_security()
        .lock()
        .map_err(|_| "Android security context lock poisoned".to_string())?
        .check_resource_url(&params.url, &resource_type)
    {
        zero_security::ResourceCheckResult::Allow => params.url,
        zero_security::ResourceCheckResult::Upgraded(url) => url,
        zero_security::ResourceCheckResult::Blocked(reason) => {
            return send_fetch_response(
                slot,
                params.request_id,
                0,
                Vec::new(),
                format!("resource blocked: {reason}").into_bytes(),
            );
        }
    };
    let method = match params.method.to_ascii_uppercase().as_str() {
        "POST" => zero_net::HttpMethod::Post,
        "PUT" => zero_net::HttpMethod::Put,
        "DELETE" => zero_net::HttpMethod::Delete,
        "PATCH" => zero_net::HttpMethod::Patch,
        "HEAD" => zero_net::HttpMethod::Head,
        "OPTIONS" => zero_net::HttpMethod::Options,
        _ => zero_net::HttpMethod::Get,
    };
    let headers = params
        .headers
        .into_iter()
        .filter(|(name, _)| !name.to_ascii_lowercase().starts_with("x-zero-"))
        .collect();
    // 请求 URL 随请求体 move，attachment 接管仍需引用它（宿主构建不可达，android 专属）
    let request_url = url;
    match zero_net::HttpClient::new().send(zero_net::HttpRequest {
        method,
        url: request_url.clone(),
        headers,
        body: params.body,
        cache_mode: zero_net::CacheMode::Default,
    }) {
        Ok(response) if response.body.len() <= MAX_RESPONSE_BYTES => {
            // 顶层导航的 attachment 响应由 browser 进程接管为下载（FR-006），不再
            // 交给页面渲染；回给 renderer 错误响应使其停留原页面。
            let disposition = header_value(&response.headers, "content-disposition").map(str::to_string);
            if resource_type == "document"
                && disposition
                    .as_deref()
                    .is_some_and(|value| value.trim_start().to_ascii_lowercase().starts_with("attachment"))
            {
                return capture_attachment_download(
                    slot,
                    params.request_id,
                    &request_url,
                    &disposition,
                    &response.body,
                );
            }
            let mut headers = response.headers;
            headers.push(("X-Zero-Resource-Type".to_string(), resource_type.to_string()));
            headers.push(("X-Zero-Final-Url".to_string(), response.url));
            send_fetch_response(slot, params.request_id, response.status_code, headers, response.body)
        }
        Ok(_) => send_fetch_response(
            slot,
            params.request_id,
            0,
            Vec::new(),
            b"resource exceeds Android IPC frame limit".to_vec(),
        ),
        Err(error) => {
            tracing::warn!(%error, url = %request_url, "android fetch failed");
            send_fetch_response(slot, params.request_id, 0, Vec::new(), error.to_string().into_bytes())
        }
    }
}

#[cfg(target_os = "android")]
fn send_fetch_response(
    slot: usize,
    request_id: u64,
    status_code: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
) -> Result<(), String> {
    // fetch 响应必须回到请求所在的槽（reader 线程上下文），不能路由到活动槽。
    send_renderer_to_slot(
        slot,
        IpcMessageKind::FetchResponse(FetchResponseParams {
            request_id,
            status_code,
            headers,
            body,
        }),
    )
}

/// 顶层导航 attachment 响应的下载接管：字节交 facade 落盘并记入 DownloadManager，
/// renderer 收到错误响应（不暴露文件路径，FR-006）。
#[cfg(target_os = "android")]
fn capture_attachment_download(
    slot: usize,
    request_id: u64,
    url: &str,
    disposition: &Option<String>,
    body: &[u8],
) -> Result<(), String> {
    let filename = derive_download_filename(disposition.as_deref(), url);
    let message = match facade::record_download(url, &filename, body) {
        Ok(()) => format!("download captured: {filename}"),
        Err(error) => {
            tracing::warn!("android download capture failed: {error}");
            format!("download failed: {error}")
        }
    };
    send_fetch_response(slot, request_id, 0, Vec::new(), message.into_bytes())
}

#[cfg(target_os = "android")]
fn renderer_attached(slot: usize) -> bool {
    renderer_slot(slot)
        .and_then(|slot_lock| slot_lock.lock().ok().map(|slot_guard| slot_guard.is_some()))
        .unwrap_or(false)
}

#[cfg(target_os = "android")]
fn send_renderer_to_slot(slot: usize, kind: IpcMessageKind) -> Result<(), String> {
    let Some(slot_lock) = renderer_slot(slot) else {
        return Err(format!("renderer slot {slot} is out of range"));
    };
    let mut slot_guard = slot_lock
        .lock()
        .map_err(|_| "Android renderer socket lock poisoned".to_string())?;
    slot_guard
        .as_mut()
        .ok_or_else(|| format!("renderer slot {slot} is not attached"))?
        .send(IpcMessage { id: 1, kind })
        .map_err(|error| error.to_string())
}

#[cfg(target_os = "android")]
fn forward_renderer_frame(
    surface_id: u64,
    navigation_epoch: u64,
    frame_id: u64,
    paint: zero_protocol::paint_snapshot::PaintSnapshotParams,
) -> Result<(), String> {
    compositor_round(
        10,
        IpcMessageKind::CompositorFrame {
            surface_id,
            navigation_epoch,
            frame_id,
            paint: Box::new(paint),
        },
    )
    .and_then(|message| match message.kind {
        IpcMessageKind::CompositorFrameResult { .. } => Ok(()),
        _ => Err("Android compositor rejected renderer frame".to_string()),
    })?;
    let frame = match compositor_round(
        11,
        IpcMessageKind::GetCompositorFrame {
            surface_id,
            navigation_epoch,
            frame_id,
        },
    )? {
        IpcMessage {
            id: 11,
            kind:
                IpcMessageKind::CompositorFrameData {
                    width,
                    height,
                    rgba,
                    shm_name,
                    gpu_image,
                    ..
                },
        } => {
            let (frame_width, frame_height, pixels) =
                resolve_page_frame_pixels(width, height, rgba, shm_name, gpu_image)?;
            AndroidPageFrame {
                width: frame_width,
                height: frame_height,
                rgba: pixels,
            }
        }
        _ => return Err("Android compositor returned an unexpected page frame".to_string()),
    };
    // 帧按其来源 surface 归档（renderer_id == slot）：多标签各回各的帧缓冲；
    // 载荷带 8 字节尺寸头，Kotlin 解码随 attach 注入的真实视口走
    let Some(frame_lock) = android_page_frame(surface_id as usize) else {
        return Err("renderer frame surface is out of range".to_string());
    };
    *frame_lock
        .lock()
        .map_err(|_| "Android page frame lock poisoned".to_string())? = Some(frame);
    let Some(meta_lock) = android_page_meta(surface_id as usize) else {
        return Err("renderer frame surface is out of range".to_string());
    };
    // 刀㊼（2026-12-27）：滚动镜像按代际保持——同文档帧（动态重渲染/图片到达）
    // 保留现值（compositor 侧同代不清滚动，镜像归零会让下一次增量把视口拽回
    // 顶部）；换代帧归零（compositor 侧刀㊼ 同步：新文档从顶部开始）。
    if let Ok(mut meta) = meta_lock.lock() {
        let scroll_y = match meta.as_ref() {
            Some((old_surface, old_epoch, _, scroll))
                if *old_surface == surface_id && *old_epoch == navigation_epoch =>
            {
                *scroll
            }
            _ => 0.0,
        };
        *meta = Some((surface_id, navigation_epoch, frame_id, scroll_y));
    }
    // 帧到达即递增槽版本号：Kotlin 轮询感知后拉 nativeLatestPageFrame 上屏
    // （帧陈旧根治——事件驱动替代固定延迟拉帧窗口）。
    bump_page_frame_version(surface_id as usize);
    Ok(())
}

/// P100 返修（F1）：renderer 拆批像素中继给 compositor Service。批先于其帧
/// 转发（消息循环按到达序逐条 round trip），compositor 收批挂起、帧到达时按
/// epoch 注入 surface 缓存。
#[cfg(target_os = "android")]
fn forward_renderer_image_batch(
    surface_id: u64,
    navigation_epoch: u64,
    payloads: Vec<zero_protocol::paint_snapshot::IpcImagePayload>,
) -> Result<(), String> {
    match compositor_round(
        12,
        IpcMessageKind::ImagePayloadBatch {
            surface_id: Some(surface_id),
            navigation_epoch,
            payloads,
        },
    )? {
        IpcMessage {
            id: 12,
            kind: IpcMessageKind::Ok,
        } => Ok(()),
        _ => Err("Android compositor rejected renderer image batch".to_string()),
    }
}

/// Runs one send/recv round trip against the compositor Service. A transport
/// failure means the compositor process is gone: drop the zombie transport
/// in place (renderer 断连恢复的对称面，android-browser goal M3 切片 3) so the
/// restarted Service can re-run the attach protocol. "Not attached" is not a
/// transport failure and leaves the slot untouched.
#[cfg(target_os = "android")]
fn compositor_round(id: u64, kind: IpcMessageKind) -> Result<IpcMessage, String> {
    const ROUND_TIMEOUT: Option<std::time::Duration> = Some(std::time::Duration::from_secs(5));
    const ROUND_ATTEMPTS: usize = 3;
    let mut slot = android_compositor()
        .lock()
        .map_err(|_| "Android compositor socket lock poisoned".to_string())?;
    let outcome = match slot.as_mut() {
        Some(transport) => {
            // 刀㊼（2026-12-27）：recv 有界化——滚动高频调用在合成器重光栅负载下曾
            // 无限阻塞，executor 线程卡死→后续增量全部堆积→滚动彻底冻结（荣耀真机
            // 实报「先能滚后上下均死」）。5s×3 次有界等待；超时/慢回复**不销毁连接**
            //（可恢复——合成器可能仍在处理队列），仅真实断连（Broken pipe 族）才
            // detach 走重连恢复。
            if let Err(error) = transport.set_read_timeout(ROUND_TIMEOUT) {
                tracing::warn!("android compositor set_read_timeout failed: {error}");
            }
            let send_result = transport
                .send(IpcMessage { id, kind })
                .map_err(|error| error.to_string());
            if let Err(error) = send_result {
                if zero_protocol::transport::is_disconnected_channel_message(&error) {
                    tracing::warn!("android compositor transport detached: send failed (disconnect)");
                    *slot = None;
                    return Err(error);
                }
                return Err(error);
            }
            // id 匹配的有界接收：迟到的旧回复跳过（自愈——超时后回复终将到达，按序
            // 排队，跳过后即与最新请求对齐）。
            let mut last_error = String::new();
            for _ in 0..ROUND_ATTEMPTS {
                match transport.recv().map_err(|error| error.to_string()) {
                    Ok(message) if message.id == id => return Ok(message),
                    Ok(_) => continue,
                    Err(error) => {
                        if zero_protocol::transport::is_disconnected_channel_message(&error) {
                            tracing::warn!("android compositor transport detached: recv failed (disconnect)");
                            *slot = None;
                            return Err(error);
                        }
                        last_error = error;
                    }
                }
            }
            Err(format!(
                "compositor round timeout after {ROUND_ATTEMPTS} attempts: {last_error}"
            ))
        }
        None => Err("Android compositor socket is not attached".to_string()),
    };
    outcome
}

/// Publishes a deterministic compositor frame and reads it back from the
/// independent compositor process for Android UI verification.
#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_leizm_zeroweb_NativeBridge_nativeCompositorTestFrame(
    env: JNIEnv,
    _class: JClass,
    width: jni::sys::jint,
    height: jni::sys::jint,
) -> jbyteArray {
    let Ok(rgba) = compositor_test_frame(width, height) else {
        return std::ptr::null_mut();
    };
    env.byte_array_from_slice(&rgba)
        .map_or(std::ptr::null_mut(), |frame| frame.into_raw())
}

#[cfg(target_os = "android")]
fn compositor_test_frame(width: jni::sys::jint, height: jni::sys::jint) -> Result<Vec<u8>, String> {
    let (width, height, len) = compositor_pixel_len(width, height)?;
    let mut rgba = vec![0; len];
    // MSRV 1.85：clippy 建议的 as_chunks_mut 1.88 才稳定，保留 chunks_exact_mut
    #[allow(clippy::chunks_exact_to_as_chunks)]
    for pixel in rgba.chunks_exact_mut(4) {
        pixel.copy_from_slice(&[12, 34, 56, 255]);
    }
    compositor_round(
        2,
        IpcMessageKind::CompositorUiFrame {
            surface_id: ANDROID_COMPOSITOR_SURFACE_ID,
            width,
            height,
            rgba: rgba.clone(),
            shm_name: None,
        },
    )
    .and_then(|message| match message.kind {
        IpcMessageKind::Ok => Ok(()),
        _ => Err("Android compositor rejected UI frame".to_string()),
    })?;
    match compositor_round(
        3,
        IpcMessageKind::GetCompositorUiFrame {
            surface_id: ANDROID_COMPOSITOR_SURFACE_ID,
        },
    )? {
        IpcMessage {
            id: 3,
            kind:
                IpcMessageKind::CompositorFrameData {
                    surface_id: ANDROID_COMPOSITOR_SURFACE_ID,
                    width: returned_width,
                    height: returned_height,
                    rgba: returned_rgba,
                    shm_name,
                    gpu_image,
                    ..
                },
        } if returned_width == width && returned_height == height => {
            let (_, _, pixels) =
                resolve_page_frame_pixels(returned_width, returned_height, returned_rgba, shm_name, gpu_image)?;
            if pixels == rgba {
                Ok(pixels)
            } else {
                Err("Android compositor returned an unexpected UI frame".to_string())
            }
        }
        _ => Err("Android compositor returned an unexpected UI frame".to_string()),
    }
}

#[cfg(target_os = "android")]
fn compositor_pixel_len(width: jni::sys::jint, height: jni::sys::jint) -> Result<(u32, u32, usize), String> {
    validate_compositor_dimensions(width, height)
}

// 尺寸校验是纯逻辑，cfg 放宽到 test：bounds 契约保持宿主可测
// （android-browser goal M2 P3——JNI 桥接测试覆盖）。
#[cfg(any(target_os = "android", test))]
fn validate_compositor_dimensions(width: jni::sys::jint, height: jni::sys::jint) -> Result<(u32, u32, usize), String> {
    let width = u32::try_from(width).map_err(|_| "compositor width must be non-negative".to_string())?;
    let height = u32::try_from(height).map_err(|_| "compositor height must be non-negative".to_string())?;
    if width == 0
        || height == 0
        || width > MAX_COMPOSITOR_SURFACE_DIMENSION
        || height > MAX_COMPOSITOR_SURFACE_DIMENSION
    {
        return Err("compositor dimensions are outside Android bounds".to_string());
    }
    let len = usize::try_from(width)
        .unwrap_or(usize::MAX)
        .checked_mul(usize::try_from(height).unwrap_or(usize::MAX))
        .and_then(|pixels| pixels.checked_mul(4))
        .ok_or_else(|| "compositor frame size overflow".to_string())?;
    Ok((width, height, len))
}

#[cfg(target_os = "android")]
fn close_android_fd(fd: jni::sys::jint) {
    if fd >= 0 {
        // SAFETY: this branch rejects ownership transferred by detachFd().
        unsafe { libc::close(fd) };
    }
}

/// Sends one malformed image through the decoder socket and verifies its error reply.
#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_leizm_zeroweb_NativeBridge_nativeProbeDecoder(
    _env: JNIEnv,
    _class: JClass,
    fd: jni::sys::jint,
) -> jboolean {
    let Ok(mut transport) = zero_protocol::android_socket_transport_from_fd(fd) else {
        return JNI_FALSE;
    };
    let request = IpcMessage {
        id: 1,
        kind: IpcMessageKind::ImageDecodeRequest(ImageDecodeParams {
            request_id: 1,
            mime: "image/png".to_string(),
            bytes: vec![0, 1, 2],
        }),
    };
    if transport.send(request).is_err() {
        return JNI_FALSE;
    }

    match transport.recv() {
        Ok(IpcMessage {
            id: 1,
            kind: IpcMessageKind::ImageDecodeResult(result),
        }) if result.request_id == 1 && result.error.is_some() && result.rgba.is_empty() => JNI_TRUE,
        _ => JNI_FALSE,
    }
}

/// Verifies a compositor UI-surface round trip through the Android socket.
#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_leizm_zeroweb_NativeBridge_nativeProbeCompositor(
    _env: JNIEnv,
    _class: JClass,
    fd: jni::sys::jint,
) -> jboolean {
    let Ok(mut transport) = zero_protocol::android_socket_transport_from_fd(fd) else {
        return JNI_FALSE;
    };
    let register = IpcMessage {
        id: 1,
        kind: IpcMessageKind::CompositorRegisterUiSurface(CompositorUiSurfaceInfo {
            surface_id: 1,
            width: 1,
            height: 1,
        }),
    };
    if transport.send(register).is_err()
        || !matches!(
            transport.recv(),
            Ok(IpcMessage {
                id: 1,
                kind: IpcMessageKind::Ok
            })
        )
    {
        return JNI_FALSE;
    }
    let frame = IpcMessage {
        id: 2,
        kind: IpcMessageKind::CompositorUiFrame {
            surface_id: 1,
            width: 1,
            height: 1,
            rgba: vec![12, 34, 56, 255],
            shm_name: None,
        },
    };
    if transport.send(frame).is_err()
        || !matches!(
            transport.recv(),
            Ok(IpcMessage {
                id: 2,
                kind: IpcMessageKind::Ok
            })
        )
    {
        return JNI_FALSE;
    }
    if transport
        .send(IpcMessage {
            id: 3,
            kind: IpcMessageKind::GetCompositorUiFrame { surface_id: 1 },
        })
        .is_err()
    {
        return JNI_FALSE;
    }
    matches!(
        transport.recv(),
        Ok(IpcMessage {
            id: 3,
            kind:
                IpcMessageKind::CompositorFrameData {
                    surface_id: 1,
                    width: 1,
                    height: 1,
                    rgba,
                    ..
                },
        }) if rgba == vec![12, 34, 56, 255]
    )
    .then_some(JNI_TRUE)
    .unwrap_or(JNI_FALSE)
}

#[cfg(test)]
mod tests {
    use super::{
        MAX_COMPOSITOR_SURFACE_DIMENSION, NATIVE_VERSION, derive_download_filename, encode_page_frame, header_value,
        is_known_role, page_frame_dims, renderer_slot_id, tap_viewport_point, validate_compositor_dimensions,
        validate_page_input_text, validate_page_key, validate_page_viewport,
    };

    #[test]
    fn tap_points_reject_out_of_range_and_map_to_viewport() {
        assert_eq!(tap_viewport_point(0.0, 0.0, 320, 180), Some((0.0, 0.0)));
        assert_eq!(tap_viewport_point(0.5, 0.25, 320, 180), Some((160.0, 45.0)));
        assert_eq!(tap_viewport_point(1.0, 1.0, 412, 914), Some((412.0, 914.0)));
        assert!(tap_viewport_point(-0.01, 0.5, 320, 180).is_none());
        assert!(tap_viewport_point(1.01, 0.5, 320, 180).is_none());
        assert!(tap_viewport_point(0.5, f32::NAN, 320, 180).is_none());
        assert!(tap_viewport_point(f32::INFINITY, 0.5, 320, 180).is_none());
    }

    #[test]
    fn page_viewports_reject_out_of_bounds_and_accept_display_driven_sizes() {
        assert!(validate_page_viewport(0, 180, 1.0).is_err());
        assert!(validate_page_viewport(320, 0, 1.0).is_err());
        assert!(validate_page_viewport(-1, 180, 1.0).is_err());
        assert!(validate_page_viewport(320, 180, 0.0).is_err());
        assert!(validate_page_viewport(320, 180, f32::NAN).is_err());
        assert!(validate_page_viewport(320, 180, 8.5).is_err());
        assert_eq!(validate_page_viewport(412, 914, 2.625), Ok((412, 914, 2.625)));
        assert_eq!(
            validate_page_viewport(MAX_COMPOSITOR_SURFACE_DIMENSION as i32, 180, 1.0),
            Ok((MAX_COMPOSITOR_SURFACE_DIMENSION, 180, 1.0))
        );
    }

    #[test]
    fn page_frames_require_bounded_dims_matching_payload() {
        assert!(page_frame_dims(0, 180, 0).is_err());
        assert!(page_frame_dims(320, 0, 0).is_err());
        assert!(page_frame_dims(MAX_COMPOSITOR_SURFACE_DIMENSION + 1, 180, 0).is_err());
        assert!(page_frame_dims(320, 180, 320 * 180 * 4 - 1).is_err());
        assert_eq!(page_frame_dims(320, 180, 320 * 180 * 4), Ok((320, 180)));
    }

    #[test]
    fn page_frames_carry_little_endian_dims_header() {
        let payload = encode_page_frame(320, 180, &[1, 2, 3, 4]);
        assert_eq!(&payload[..8], &[320u32.to_le_bytes(), 180u32.to_le_bytes()].concat());
        assert_eq!(&payload[8..], &[1, 2, 3, 4]);
    }

    #[test]
    fn page_input_text_requires_nonempty_bounded_batch() {
        assert!(validate_page_input_text("中文").is_ok());
        assert!(validate_page_input_text(" ").is_ok(), "空白符是合法输入");
        assert!(validate_page_input_text("").is_err());
        assert!(validate_page_input_text(&"x".repeat(4096)).is_ok());
        assert!(validate_page_input_text(&"x".repeat(4097)).is_err());
    }

    #[test]
    fn page_keys_are_whitelisted_to_default_action_keys() {
        assert_eq!(validate_page_key("Backspace"), Ok("Backspace"));
        assert_eq!(validate_page_key("Enter"), Ok("Enter"));
        assert!(validate_page_key("Shift").is_err());
        assert!(validate_page_key("").is_err());
    }

    #[test]
    fn http_header_lookup_is_case_insensitive() {
        let headers = vec![("Content-Disposition".to_string(), "attachment".to_string())];
        assert_eq!(header_value(&headers, "content-disposition"), Some("attachment"));
        assert_eq!(header_value(&headers, "CONTENT-DISPOSITION"), Some("attachment"));
        assert_eq!(header_value(&headers, "content-length"), None);
    }

    #[test]
    fn download_filenames_prefer_disposition_then_url_then_fallback() {
        assert_eq!(
            derive_download_filename(Some("attachment; filename=\"年度报告.pdf\""), "https://a.b/x"),
            "年度报告.pdf"
        );
        assert_eq!(
            derive_download_filename(Some("attachment; filename=report.pdf"), "https://a.b/x"),
            "report.pdf"
        );
        assert_eq!(
            derive_download_filename(Some("attachment"), "https://a.b/path/档案?dl=1#frag"),
            "档案"
        );
        assert_eq!(derive_download_filename(None, "https://a.b/"), "download");
    }

    #[test]
    fn download_filenames_strip_path_and_control_characters() {
        // 路径穿越被剥离分隔符，无法逃逸下载目录
        assert_eq!(
            derive_download_filename(Some("attachment; filename=../../etc/passwd"), "https://a.b/x"),
            "....etcpasswd"
        );
        assert_eq!(
            derive_download_filename(Some("attachment; filename=\"a/b\\c\""), "https://a.b/x"),
            "abc"
        );
        // 文件名非法时回退 URL 末段；URL 也无末段时兜底 download
        assert_eq!(
            derive_download_filename(Some("attachment; filename=\"..\""), "https://a.b/x"),
            "x"
        );
        assert_eq!(
            derive_download_filename(Some("attachment; filename=\"\""), "https://a.b/"),
            "download"
        );
        // 超长名截断至 100 字符
        let truncated = derive_download_filename(Some(&format!("attachment; filename={}", "x".repeat(300))), "u");
        assert_eq!(truncated.chars().count(), 100);
    }

    #[test]
    fn renderer_slots_map_to_u64_ids_within_eight() {
        assert_eq!(renderer_slot_id(0), Ok(0));
        assert_eq!(renderer_slot_id(7), Ok(7));
        assert!(renderer_slot_id(8).is_err());
        assert!(renderer_slot_id(-1).is_err());
    }

    #[test]
    fn only_declared_process_roles_are_accepted() {
        assert!(is_known_role("renderer"));
        assert!(is_known_role("compositor"));
        assert!(is_known_role("image-decoder"));
        assert!(!is_known_role("browser"));
        assert!(!is_known_role("renderer0"));
    }

    #[test]
    fn compositor_dimensions_reject_out_of_bounds() {
        assert!(validate_compositor_dimensions(0, 100).is_err());
        assert!(validate_compositor_dimensions(100, 0).is_err());
        assert!(validate_compositor_dimensions(-1, 100).is_err());
        assert!(validate_compositor_dimensions(100, -1).is_err());
        assert!(validate_compositor_dimensions(MAX_COMPOSITOR_SURFACE_DIMENSION as i32 + 1, 100).is_err());
        assert!(validate_compositor_dimensions(100, MAX_COMPOSITOR_SURFACE_DIMENSION as i32 + 1).is_err());
    }

    #[test]
    fn compositor_dimensions_accept_bounded_size_and_compute_rgba_len() {
        assert_eq!(validate_compositor_dimensions(1, 1), Ok((1, 1, 4)));
        assert_eq!(
            validate_compositor_dimensions(
                MAX_COMPOSITOR_SURFACE_DIMENSION as i32,
                MAX_COMPOSITOR_SURFACE_DIMENSION as i32
            ),
            Ok((
                MAX_COMPOSITOR_SURFACE_DIMENSION,
                MAX_COMPOSITOR_SURFACE_DIMENSION,
                4_096 * 4_096 * 4
            ))
        );
    }

    #[test]
    fn native_version_exposes_product_prefix() {
        assert!(NATIVE_VERSION.starts_with("ZeroWeb Android"));
    }
}
