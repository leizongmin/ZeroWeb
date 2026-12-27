//! Android chrome 对 Rust browser shell 的单一状态入口。

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use jni::JNIEnv;
use jni::objects::{JClass, JString};
use jni::sys::{JNI_FALSE, JNI_TRUE, jboolean, jstring};
use serde_json::{Value, json};
use zero_browser_shell::{BrowserShell, History, ProfilePaths, SearchEngine, TabId};

const MAX_URL_BYTES: usize = 16 * 1024;
const MAX_LIST_ITEMS: usize = 200;

/// RFC §6.3：8 个预声明 renderer isolated Service slots。
pub(crate) const RENDERER_SLOT_COUNT: usize = 8;

struct AndroidBrowser {
    shell: BrowserShell,
    paths: ProfilePaths,
    /// profile 根目录（下载字节落 `<root>/downloads/`；宿主仅测试触达，定向豁免）。
    #[allow(dead_code)]
    root: PathBuf,
    revision: u64,
    /// tab → renderer slot 亲和（RFC §6.3 换槽模型）。槽是稀缺资源：标签首次
    /// 需要渲染时分配，超量按 LRU 逐出（挂起语义：切回该标签时重新导航）。
    tab_slots: HashMap<TabId, usize>,
    /// 每个槽最近服务的 tab（LRU 逐出依据）；None = 空闲槽。
    slot_tenants: [Option<TabId>; RENDERER_SLOT_COUNT],
    // LRU 时钟仅 android 运行时消费（宿主只有测试触达），定向豁免 dead_code。
    #[allow(dead_code)]
    slot_use_clock: u64,
    #[allow(dead_code)]
    slot_last_use: [u64; RENDERER_SLOT_COUNT],
}

static BROWSER: OnceLock<Mutex<Option<AndroidBrowser>>> = OnceLock::new();

fn browser() -> &'static Mutex<Option<AndroidBrowser>> {
    BROWSER.get_or_init(|| Mutex::new(None))
}

/// 宿主进程文件级 tracing（诊断面）：Android app 进程 stdout 不进 logcat，
/// host 侧（fetch 代理/槽位管理）日志写 `<profile>/zw-host-log.txt` 供 adb pull。
/// 仅 android cfg；desktop 用例环境不触达。
#[cfg(target_os = "android")]
fn init_file_tracing(root: &std::path::Path) {
    static INIT: OnceLock<()> = OnceLock::new();
    INIT.get_or_init(|| {
        // panic=abort 进程（cdylib）stderr 不进 logcat；renderer 等角色进程不经过
        // load_profile，故 hook 统一走 logcat（liblog），见 lib.rs panic_logcat。
        crate::panic_logcat::install();
        // load_profile 时点 profile 目录可能尚未建立（首启 ProfilePaths 惰性创建），
        // 显式兜底。
        if std::fs::create_dir_all(root).is_err() {
            return;
        }
        let Ok(file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(root.join("zw-host-log.txt"))
        else {
            return;
        };
        let _ = tracing_subscriber::fmt()
            .with_max_level(tracing::Level::DEBUG)
            .with_ansi(false)
            .with_writer(std::sync::Mutex::new(file))
            .try_init();
        tracing::info!("android host tracing initialized (file writer)");
    });
}

pub(crate) fn load_profile(root: &str) -> Result<String, String> {
    if root.is_empty() {
        return Err("Android profile path is empty".to_string());
    }
    let root = PathBuf::from(root);
    let paths = ProfilePaths::new(root.clone());
    #[cfg(target_os = "android")]
    init_file_tracing(&root);
    let mut shell = BrowserShell::load_profile(&paths);
    // 启动空标签装载欢迎页（R3，桌面 init_default_tab 同语义）：活动标签无 URL 时
    // 补记 zero://newtab 初始导航（会话恢复的标签有 URL，不受影响）。
    if let Some(id) = shell.active_tab_id()
        && shell.active_tab().and_then(|tab| tab.url()).is_none()
    {
        shell.record_initial_navigation(id, "zero://newtab");
    }
    let mut state = browser()
        .lock()
        .map_err(|_| "Android browser state lock poisoned".to_string())?;
    *state = Some(AndroidBrowser {
        shell,
        paths,
        root,
        revision: 1,
        tab_slots: HashMap::new(),
        slot_tenants: [None; RENDERER_SLOT_COUNT],
        slot_use_clock: 0,
        slot_last_use: [0; RENDERER_SLOT_COUNT],
    });
    snapshot_locked(&state)
}

pub(crate) fn snapshot() -> Result<String, String> {
    let state = browser()
        .lock()
        .map_err(|_| "Android browser state lock poisoned".to_string())?;
    snapshot_locked(&state)
}

pub(crate) fn navigate(url: &str) -> Result<String, String> {
    // 地址栏输入管线（R2）：裸词/裸域名经 normalize_url 归一为 URL 或搜索 URL，
    // 对齐桌面 apps/browser 的 navigate_to 链；仅空输入与超长输入报错。返回归一
    // 后的 URL——renderer 装载必须用归一值（原始输入可能是裸词，reqwest 无法
    // 抓取非绝对 URL）。
    let url = normalized_url_input(url)?;
    #[cfg(target_os = "android")]
    tracing::info!(url = %url, "android facade navigate (normalized)");
    mutate(|browser| browser.shell.navigate(&url))?;
    Ok(url)
}

pub(crate) fn new_tab() -> Result<(), String> {
    mutate(|browser| {
        let id = browser.shell.new_tab(None);
        // 新标签页装载 zero://newtab 欢迎页（对齐桌面 load_welcome_page 的 T4-I6
        // 初始导航记账——仅在该标签尚无 URL 时写入，不推重复条目）。
        browser.shell.record_initial_navigation(id, "zero://newtab");
    })
}

pub(crate) fn new_tab_with_url(url: &str) -> Result<(), String> {
    // 外部 intent 入口保持 http(s) 白名单（ACTION_VIEW 契约；地址栏输入走
    // normalize_url 管线，与此处无关）。renderer 网络栈也只处理 http(s) 文档。
    let url = validated_http_url(url)?;
    mutate(|browser| {
        browser.shell.new_tab(Some(url));
    })
}

pub(crate) fn close_tab(id: u64) -> Result<(), String> {
    mutate(|browser| {
        browser.shell.close_tab(TabId(id));
        if browser.shell.is_empty() {
            let new_id = browser.shell.new_tab(None);
            browser.shell.record_initial_navigation(new_id, "zero://newtab");
        }
    })?;
    release_tab_slot(id)?;
    Ok(())
}

pub(crate) fn select_tab(id: u64) -> Result<(), String> {
    mutate(|browser| browser.shell.switch_tab(TabId(id)))
}

pub(crate) fn go_back() -> Result<bool, String> {
    let mut state = browser()
        .lock()
        .map_err(|_| "Android browser state lock poisoned".to_string())?;
    let browser = state
        .as_mut()
        .ok_or_else(|| "Android browser profile is not initialized".to_string())?;
    let did_navigate = browser.shell.go_back();
    if did_navigate {
        browser.shell.save_profile(&browser.paths)?;
        browser.revision = browser.revision.saturating_add(1);
    }
    Ok(did_navigate)
}

pub(crate) fn go_forward() -> Result<bool, String> {
    let mut state = browser()
        .lock()
        .map_err(|_| "Android browser state lock poisoned".to_string())?;
    let browser = state
        .as_mut()
        .ok_or_else(|| "Android browser profile is not initialized".to_string())?;
    let did_navigate = browser.shell.go_forward();
    if did_navigate {
        browser.shell.save_profile(&browser.paths)?;
        browser.revision = browser.revision.saturating_add(1);
    }
    Ok(did_navigate)
}

pub(crate) fn toggle_bookmark() -> Result<(), String> {
    mutate(|browser| {
        browser.shell.toggle_current_bookmark();
    })
}

pub(crate) fn remove_bookmark(url: &str) -> Result<(), String> {
    // 书签 URL 按存储串精确匹配删除：仅做边界校验（host 输入不可信），不设
    // scheme 限制——zero:// 内部页同样可被收藏后移除（桌面 remove_bookmark_by_url
    // 同为无 scheme 约束的精确匹配）。
    let url = url.trim();
    if url.is_empty() || url.len() > MAX_URL_BYTES {
        return Err("URL must be between 1 and 16384 bytes".to_string());
    }
    mutate(|browser| {
        browser.shell.remove_bookmark_by_url(url);
    })
}

pub(crate) fn clear_history() -> Result<(), String> {
    mutate(|browser| browser.shell.history_mut().clear())
}

// 以下槽管理入口仅被 android cfg 的 JNI 路径调用（宿主仅测试触达）。
#[allow(dead_code)]
/// 活动标签的渲染槽（只读；snapshot 驱动 Kotlin 绑槽用）。
pub(crate) fn active_tab_slot() -> Result<Option<usize>, String> {
    let state = browser()
        .lock()
        .map_err(|_| "Android browser state lock poisoned".to_string())?;
    let browser = state
        .as_ref()
        .ok_or_else(|| "Android browser profile is not initialized".to_string())?;
    Ok(browser
        .shell
        .active_tab_id()
        .and_then(|id| browser.tab_slots.get(&id).copied()))
}

#[allow(dead_code)]
/// 触碰活动标签的 LRU 时钟（切标签时保持其槽不被逐出）；已分配则返回槽号。
pub(crate) fn touch_active_tab_slot() -> Result<Option<usize>, String> {
    let mut state = browser()
        .lock()
        .map_err(|_| "Android browser state lock poisoned".to_string())?;
    let browser = state
        .as_mut()
        .ok_or_else(|| "Android browser profile is not initialized".to_string())?;
    let Some(tab) = browser.shell.active_tab_id() else {
        return Ok(None);
    };
    let Some(&slot) = browser.tab_slots.get(&tab) else {
        return Ok(None);
    };
    browser.slot_use_clock = browser.slot_use_clock.wrapping_add(1);
    browser.slot_last_use[slot] = browser.slot_use_clock;
    Ok(Some(slot))
}

#[allow(dead_code)]
/// 为活动标签分配渲染槽：优先空闲槽；8 槽全满时按 LRU 逐出最旧租户
/// （RFC §6.3「超额标签 LRU 挂起」——被逐标签切回时需重新导航）。
/// 返回 (槽号, 被逐出的旧 tab id)；JNI 层负责清除被逐槽的 transport。
pub(crate) fn assign_active_tab_slot() -> Result<(usize, Option<u64>), String> {
    let mut state = browser()
        .lock()
        .map_err(|_| "Android browser state lock poisoned".to_string())?;
    let browser = state
        .as_mut()
        .ok_or_else(|| "Android browser profile is not initialized".to_string())?;
    let Some(tab) = browser.shell.active_tab_id() else {
        return Err("Android browser has no active tab".to_string());
    };
    browser.slot_use_clock = browser.slot_use_clock.wrapping_add(1);
    let clock = browser.slot_use_clock;
    let mut evicted = None;
    let slot = match browser.tab_slots.get(&tab).copied() {
        Some(slot) => slot,
        None => {
            let idle = (0..RENDERER_SLOT_COUNT).find(|&i| browser.slot_tenants[i].is_none());
            let slot = match idle {
                Some(slot) => slot,
                None => (0..RENDERER_SLOT_COUNT)
                    .min_by_key(|&i| browser.slot_last_use[i])
                    .expect("RENDERER_SLOT_COUNT > 0"),
            };
            if let Some(old_tenant) = browser.slot_tenants[slot].replace(tab) {
                browser.tab_slots.remove(&old_tenant);
                evicted = Some(old_tenant.0);
            }
            browser.tab_slots.insert(tab, slot);
            slot
        }
    };
    browser.slot_tenants[slot] = Some(tab);
    browser.slot_last_use[slot] = clock;
    Ok((slot, evicted))
}

/// 标签关闭时回收其渲染槽。返回释放的槽号（无槽则 None）。
pub(crate) fn release_tab_slot(tab_id: u64) -> Result<Option<usize>, String> {
    let mut state = browser()
        .lock()
        .map_err(|_| "Android browser state lock poisoned".to_string())?;
    let browser = state
        .as_mut()
        .ok_or_else(|| "Android browser profile is not initialized".to_string())?;
    if let Some(slot) = browser.tab_slots.remove(&TabId(tab_id)) {
        if browser.slot_tenants[slot] == Some(TabId(tab_id)) {
            browser.slot_tenants[slot] = None;
        }
        return Ok(Some(slot));
    }
    Ok(None)
}

/// 只读查询某标签当前占用的槽（关闭标签前供 JNI 层定位待清理的 transport）。
pub(crate) fn tab_slot(tab_id: u64) -> Result<Option<usize>, String> {
    let state = browser()
        .lock()
        .map_err(|_| "Android browser state lock poisoned".to_string())?;
    let browser = state
        .as_ref()
        .ok_or_else(|| "Android browser profile is not initialized".to_string())?;
    Ok(browser.tab_slots.get(&TabId(tab_id)).copied())
}

/// 活动标签是否可后退/可前进（R4a）：shell Tab 导航栈的导航按钮启用态唯一判定源
/// （`Tab::can_go_back` / `Tab::can_go_forward`），经快照与 JNI 双通路暴露给 Kotlin。
pub(crate) fn can_go_back() -> Result<bool, String> {
    let state = browser()
        .lock()
        .map_err(|_| "Android browser state lock poisoned".to_string())?;
    let browser = state
        .as_ref()
        .ok_or_else(|| "Android browser profile is not initialized".to_string())?;
    Ok(browser.shell.active_tab().is_some_and(|tab| tab.can_go_back()))
}

pub(crate) fn can_go_forward() -> Result<bool, String> {
    let state = browser()
        .lock()
        .map_err(|_| "Android browser state lock poisoned".to_string())?;
    let browser = state
        .as_ref()
        .ok_or_else(|| "Android browser profile is not initialized".to_string())?;
    Ok(browser.shell.active_tab().is_some_and(|tab| tab.can_go_forward()))
}

/// 活动标签当前 URL（恢复渲染装载口的输入）：JNI 层据此向 renderer 重发导航，
/// shell 侧不新增历史条目（attach 补导航/断连恢复/撤销恢复共用）。
pub(crate) fn active_tab_url() -> Result<Option<String>, String> {
    let state = browser()
        .lock()
        .map_err(|_| "Android browser state lock poisoned".to_string())?;
    let browser = state
        .as_ref()
        .ok_or_else(|| "Android browser profile is not initialized".to_string())?;
    Ok(browser.shell.active_tab().and_then(|tab| tab.url()).map(str::to_string))
}

/// zero:// 内部页 HTML（R3）：Android 桥上唯一的内部页是欢迎页——任意 `zero://`
/// 导航都生成欢迎页 HTML（对齐桌面 `load_local_tab_url` 的 zero:// 兜底分支）。
/// HTML 按当前历史与搜索引擎即时生成（桌面 t12-t14/t31-t33 同语义）。
// 仅被 android cfg 的 navigate_renderer 调用（宿主仅测试触达）。
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub(crate) fn internal_page_html(url: &str) -> Result<Option<String>, String> {
    if !url.starts_with("zero://") {
        return Ok(None);
    }
    let state = browser()
        .lock()
        .map_err(|_| "Android browser state lock poisoned".to_string())?;
    let browser = state
        .as_ref()
        .ok_or_else(|| "Android browser profile is not initialized".to_string())?;
    Ok(Some(generate_welcome_html(
        browser.shell.history(),
        browser.shell.settings().search_engine,
    )))
}

#[cfg(target_os = "android")]
pub(crate) fn page_loaded(title: &str) -> Result<(), String> {
    mutate(|browser| browser.shell.on_page_loaded(title))
}

/// 指定槽的页面装载回调（多 tab 帧路由）：TitleChanged 按「来源槽→tab」路由
/// （slot_tenants 反查）——路由到活动 tab 会在多 tab 并发装载时串扰 title 与
/// history（2026-12-27 荣耀真机取证：example.com tab 的 title 被新闻 tab 覆盖）。
/// 槽无租户（已释放竞态）回落活动 tab 保守兼容。
pub(crate) fn page_loaded_for_slot(slot: usize, title: &str) -> Result<(), String> {
    mutate(|browser| {
        let tab_id = browser
            .slot_tenants
            .get(slot)
            .copied()
            .flatten()
            .map(|t| t.0);
        match tab_id {
            Some(id) => browser.shell.on_page_loaded_for_tab(id, title),
            None => browser.shell.on_page_loaded(title),
        }
    })
}

/// 渲染端自导航提交同步（刀㊼）：链接点击/脚本跳转的 http(s) 导航由 renderer
/// 自载（navigate_with 仅对 zero:// 发 TabNavigateRequest）——shell 完全不知情，
/// 地址栏/会话历史停滞在旧页（morning.work 真机实报；桌面 78c64f81d 同款问题
/// 的 Android 面）。按 tab 帧路由（slot_tenants 反查）同步；槽无租户回落活动
/// tab 保守兼容。幂等：URL 未变（shell 主动导航回执的重复提交）由 shell 层跳过。
pub(crate) fn page_navigated_for_slot(slot: usize, url: &str) -> Result<(), String> {
    mutate(|browser| {
        let tab_id = browser
            .slot_tenants
            .get(slot)
            .copied()
            .flatten()
            .map(|t| t.0);
        match tab_id {
            Some(id) => browser.shell.renderer_navigated_for_tab(id, url),
            None => browser.shell.navigate(url),
        }
    })
}

#[allow(dead_code)]
/// 记录并落盘一次下载（FR-006 browser 进程接管）：字节写入 `<profile>/downloads/`
/// （文件名前缀 DownloadId 防碰撞，展示名保持干净），DownloadManager 记完成态并随
/// profile 持久化；写盘失败标 Failed，不伪造完成记录。文件路径不回传 renderer。
pub(crate) fn record_download(url: &str, filename: &str, body: &[u8]) -> Result<(), String> {
    let mut state = browser()
        .lock()
        .map_err(|_| "Android browser state lock poisoned".to_string())?;
    let browser = state
        .as_mut()
        .ok_or_else(|| "Android browser profile is not initialized".to_string())?;
    let id = browser.shell.downloads_mut().start_download(url, filename);
    let dir = browser.root.join("downloads");
    let outcome = std::fs::create_dir_all(&dir)
        .and_then(|()| std::fs::write(dir.join(format!("{}-{filename}", id.0)), body))
        .map_err(|error| format!("write download failed: {error}"));
    match outcome {
        Ok(()) => {
            let total = body.len() as u64;
            browser.shell.downloads_mut().update_progress(id, total, Some(total));
            browser.shell.downloads_mut().mark_completed(id);
        }
        Err(error) => {
            browser.shell.downloads_mut().mark_failed(id);
            browser.shell.save_profile(&browser.paths)?;
            return Err(error);
        }
    }
    browser.shell.save_profile(&browser.paths)?;
    browser.revision = browser.revision.saturating_add(1);
    Ok(())
}

fn mutate(update: impl FnOnce(&mut AndroidBrowser)) -> Result<(), String> {
    let mut state = browser()
        .lock()
        .map_err(|_| "Android browser state lock poisoned".to_string())?;
    let browser = state
        .as_mut()
        .ok_or_else(|| "Android browser profile is not initialized".to_string())?;
    update(browser);
    browser.shell.save_profile(&browser.paths)?;
    browser.revision = browser.revision.saturating_add(1);
    Ok(())
}

fn snapshot_locked(state: &Option<AndroidBrowser>) -> Result<String, String> {
    let browser = state
        .as_ref()
        .ok_or_else(|| "Android browser profile is not initialized".to_string())?;
    let active_tab_id = browser.shell.active_tab_id().map(|id| id.0);
    // 活动槽在持锁状态下内联读取（active_tab_slot() 会重入 browser 锁）。
    let active_renderer_slot = browser
        .shell
        .active_tab_id()
        .and_then(|id| browser.tab_slots.get(&id).copied());
    let tabs: Vec<Value> = browser
        .shell
        .tabs()
        .map(|tab| {
            json!({
                "id": tab.id().0,
                "url": tab.url(),
                "title": tab.title(),
                "loading": tab.is_loading(),
                "crashed": tab.is_crashed(),
                "rendererSlot": browser.tab_slots.get(&tab.id()).copied(),
            })
        })
        .collect();
    let bookmarks: Vec<Value> = browser
        .shell
        .bookmarks()
        .iter()
        .take(MAX_LIST_ITEMS)
        .map(|bookmark| json!({ "title": bookmark.title(), "url": bookmark.url() }))
        .collect();
    let history: Vec<Value> = browser
        .shell
        .history()
        .iter()
        .take(MAX_LIST_ITEMS)
        .map(|entry| json!({ "title": entry.title(), "url": entry.url() }))
        .collect();
    let downloads: Vec<Value> = browser
        .shell
        .downloads()
        .iter()
        .take(MAX_LIST_ITEMS)
        .map(|download| {
            json!({
                "id": download.id().0,
                "url": download.url(),
                "filename": download.filename(),
                "downloadedBytes": download.downloaded_bytes(),
                "totalBytes": download.total_bytes(),
                "state": format!("{:?}", download.state()),
            })
        })
        .collect();
    serde_json::to_string(&json!({
        "revision": browser.revision,
        "activeTabId": active_tab_id,
        "activeRendererSlot": active_renderer_slot,
        // R4a：活动标签导航按钮启用态（Tab::can_go_back/can_go_forward 唯一判定源）
        "canGoBack": browser.shell.active_tab().is_some_and(|tab| tab.can_go_back()),
        "canGoForward": browser.shell.active_tab().is_some_and(|tab| tab.can_go_forward()),
        "tabs": tabs,
        "bookmarked": browser.shell.is_current_page_bookmarked(),
        "bookmarkCount": browser.shell.bookmarks().len(),
        "historyCount": browser.shell.history().len(),
        "downloadCount": browser.shell.downloads().len(),
        "bookmarks": bookmarks,
        "history": history,
        "downloads": downloads,
    }))
    .map_err(|error| format!("serialize Android browser snapshot failed: {error}"))
}

/// 地址栏输入边界 + 归一（R2）：空输入与超长输入报错（Kotlin 输入视为不可信），
/// 其余交 [`normalize_url`] 归一为 URL 或搜索 URL。
fn normalized_url_input(url: &str) -> Result<String, String> {
    let input = url.trim();
    if input.is_empty() || input.len() > MAX_URL_BYTES {
        return Err("URL must be between 1 and 16384 bytes".to_string());
    }
    let state = browser()
        .lock()
        .map_err(|_| "Android browser state lock poisoned".to_string())?;
    let browser = state
        .as_ref()
        .ok_or_else(|| "Android browser profile is not initialized".to_string())?;
    Ok(normalize_url(input, &browser.shell))
}

/// 外部 intent URL 边界（ACTION_VIEW 契约）：非空、有界、仅 http(s)。
fn validated_http_url(url: &str) -> Result<&str, String> {
    let url = url.trim();
    if url.is_empty() || url.len() > MAX_URL_BYTES {
        return Err("URL must be between 1 and 16384 bytes".to_string());
    }
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err("only HTTP(S) URLs are accepted".to_string());
    }
    Ok(url)
}

// ── normalize_url：桌面地址栏输入管线的移植副本 ──────────────────────────────
// 算法复制自 apps/browser/src/app_platform.rs `normalize_url` 及其辅助函数
// （Android 不依赖桌面 browser crate；桌面侧改动时需同步本副本，行为锚点为
// 桌面 normalize_url_scheme_heuristics_table 测试表——本文件测试表与之同源）。

/// 拆分无 scheme 输入的 authority 段与其余部分（path/query/fragment）。
fn split_authority(input: &str) -> (&str, &str) {
    match input.find(['/', '?', '#']) {
        Some(i) => (&input[..i], &input[i..]),
        None => (input, ""),
    }
}

/// 提取 authority 段中的主机名：剥离数字端口与 IPv6 方括号。
/// `127.0.0.1:8080` → `127.0.0.1`、`[::1]:8080` → `::1`；端口非数字时原样返回。
fn authority_host(authority: &str) -> &str {
    if let Some(rest) = authority.strip_prefix('[') {
        return match rest.split_once(']') {
            Some((host, _)) => host,
            None => authority,
        };
    }
    match authority.rsplit_once(':') {
        Some((host, port)) if port.parse::<u16>().is_ok() => host,
        _ => authority,
    }
}

/// authority 段是否含空白字符。空白不可能是合法 host 的一部分
///（https://url.spec.whatwg.org/#host-writing），含空白的「词 :数字」输入
///（如 `meeting at 10:30`、`尺寸 16:9`）应维持搜索回退而非拼成 URL。
fn authority_has_whitespace(authority: &str) -> bool {
    authority.chars().any(char::is_whitespace)
}

/// authority 以 `[` 开头时的 IPv6 方括号形态校验：必须有 `]`，且 `]` 后只允许为空
/// 或 `:数字端口`。`[::1]`、`[::1]:8080` 合法；`[::1junk`（无 `]`）与
/// `[::1]junk`、`[::1]:abc`（`]` 后带残渣）不是合法 URL authority。
fn bracketed_authority_wellformed(authority: &str) -> bool {
    let Some(rest) = authority.strip_prefix('[') else {
        return false;
    };
    match rest.split_once(']') {
        Some((_, tail)) => tail.is_empty() || tail.strip_prefix(':').is_some_and(|port| port.parse::<u16>().is_ok()),
        None => false,
    }
}

/// authority 段是否为 `host:port` 且端口为数字（1-65535，u16 可解析）。
/// 这是 URL 而非搜索词的强信号。
fn authority_has_numeric_port(authority: &str) -> bool {
    if let Some(rest) = authority.strip_prefix('[') {
        return match rest.split_once(']') {
            Some((_, tail)) => tail.strip_prefix(':').is_some_and(|port| port.parse::<u16>().is_ok()),
            None => false,
        };
    }
    authority
        .rsplit_once(':')
        .is_some_and(|(_, port)| port.parse::<u16>().is_ok())
}

/// 主机是否为回环/本机/私网地址（无 scheme 输入时应用 `http://` 而非 https 升级）。
///
/// 覆盖 localhost、`*.localhost`（RFC 6761 §6.3：localhost 恒为回环）、127.0.0.0/8、
/// ::1 与 RFC 1918 私网段（10/8、172.16/12、192.168/16）——本地/内网服务通常无
/// TLS，对齐 Chrome 地址栏对本机主机的 https 升级豁免。
fn host_is_local_or_private(host: &str) -> bool {
    let lower = host.to_ascii_lowercase();
    if lower == "localhost" || lower.ends_with(".localhost") {
        return true;
    }
    match host.parse::<std::net::IpAddr>() {
        Ok(std::net::IpAddr::V4(v4)) => v4.is_loopback() || v4.is_private(),
        Ok(std::net::IpAddr::V6(v6)) => v6.is_loopback(),
        Err(_) => false,
    }
}

/// URL 规范化 — 支持 URL 和搜索引擎回退（桌面 `normalize_url` 移植副本）。
///
/// 无 scheme 输入的 scheme 启发式（对齐 Chrome 地址栏，https://url.spec.whatwg.org/）：
/// - 回环/本机/私网主机（localhost、`*.localhost`、127.0.0.0/8、::1、10/8、172.16/12、
///   192.168/16）用 `http://`——本地/内网服务通常无 TLS，https 升级必然失败；
/// - 公网域名维持 `https://` 升级；
/// - `host:port`（端口为数字）是 URL 而非搜索词的强信号；
/// - authority 含空白（多词搜索查询）或方括号 IPv6 形态残缺/带残渣时维持搜索回退；
/// - 其余输入维持搜索引擎回退。
fn normalize_url(input: &str, shell: &BrowserShell) -> String {
    if input.starts_with("http://")
        || input.starts_with("https://")
        || input.starts_with("ftp://")
        || input.starts_with("file://")
        || input.starts_with("data:")
        || input.starts_with("zero://")
    {
        return input.to_string();
    }
    // view-source:<url> 原样透传：导航入口拆出内层 URL 后再经本函数规范化
    if input.starts_with("view-source:") {
        return input.to_string();
    }

    let (authority, rest) = split_authority(input);
    // authority 含空白时不可能是合法 host（https://url.spec.whatwg.org/#host-writing），
    // 含空格的冒号查询（如 `meeting at 10:30`、`尺寸 16:9`）维持搜索回退
    if authority_has_whitespace(authority) {
        return shell.settings().search(input);
    }
    // 方括号 IPv6 authority 残缺或带残渣（`[::1junk`、`[::1]junk`、`[::1]:abc`）
    // 不是合法 URL authority（https://url.spec.whatwg.org/#host-writing），维持搜索回退
    if authority.starts_with('[') && !bracketed_authority_wellformed(authority) {
        return shell.settings().search(input);
    }
    // 裸 IPv6（如 ::1）：仅回环识别为 URL，且主机须加方括号才是合法 URL
    //（https://url.spec.whatwg.org/#host-writing）；其余维持搜索回退
    if !authority.starts_with('[')
        && let Ok(v6) = authority.parse::<std::net::Ipv6Addr>()
    {
        if v6.is_loopback() {
            return format!("http://[{authority}]{rest}");
        }
        return shell.settings().search(input);
    }

    if host_is_local_or_private(authority_host(authority)) {
        return format!("http://{authority}{rest}");
    }
    if input.contains('.') && !input.contains(' ') {
        return format!("https://{input}");
    }
    // host:port（数字端口）是 URL 强信号；主机类别无法判断时维持 https 升级
    if authority_has_numeric_port(authority) {
        return format!("https://{input}");
    }
    shell.settings().search(input)
}

// ── 欢迎页（zero://newtab）HTML 生成 ────────────────────────────────────────
// 生成逻辑移植自 apps/browser/src/pages.rs `generate_welcome_html`；HTML 模板
// 直接编译期复用桌面资产文件（单一事实源，桌面 411px 移动端适配即时生效）。
// 2026-12-26：welcome 最近站点卡片化（Chrome NTP 磁贴）——注意 buildRustNative
// 的 gradle inputs 含 apps/browser fileTree（内容哈希），但 include_str 链路上
// cargo 依赖 mtime，拷贝恢复文件保留旧 mtime 会导致漏编（本轮实证），改动后
// 需 touch facade.rs 保证 APK 带上最新模板。

const WELCOME_HTML: &str = include_str!("../../../browser/assets/welcome.html");

/// HTML 文本转义（桌面 pages.rs `html_escape` 移植副本）。
fn html_escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// 提取 URL 的 authority 段作 host 显示（桌面 pages.rs `url_host` 移植副本）。
fn url_host(url: &str) -> Option<&str> {
    let rest = url.split_once("://")?.1;
    let authority = rest.split(['/', '?', '#']).next()?;
    if authority.is_empty() { None } else { Some(authority) }
}

/// 生成新标签页 HTML（桌面 `generate_welcome_html` 移植副本）：
/// 时段问候 + 日期行、中央搜索框（表单 action 为当前搜索引擎结果页）、
/// 历史最新站点（按 host 去重、最多 5 个、仅 http/https）注入「继续阅读」。
fn generate_welcome_html(history: &History, search_engine: SearchEngine) -> String {
    let (action, query_key) = match search_engine {
        SearchEngine::Baidu => ("https://www.baidu.com/s", "wd"),
        SearchEngine::Google => ("https://www.google.com/search", "q"),
        SearchEngine::Bing => ("https://www.bing.com/search", "q"),
        SearchEngine::DuckDuckGo => ("https://duckduckgo.com/", "q"),
    };
    let search_box = format!(
        r#"<form class="search-form" action="{action}" method="get"><input class="search-input" type="text" name="{query_key}" value="" placeholder="Search the web · 搜索或输入网址" aria-label="Search the web · 搜索或输入网址"></form>"#,
    );
    let mut seen_hosts = std::collections::HashSet::new();
    let mut tiles = String::new();
    for entry in history.iter() {
        let url = entry.url();
        if !(url.starts_with("http://") || url.starts_with("https://")) {
            continue;
        }
        let Some(host) = url_host(url) else {
            continue;
        };
        if !seen_hosts.insert(host) {
            continue;
        }
        let host_display = host.to_string();
        let title = entry.title().trim();
        let title = if title.is_empty() { &host_display } else { title };
        tiles.push_str(&format!(
            r#"<a class="link-tile" href="{href}"><span class="link-title">{label}</span><span class="link-sub">{sub}</span></a>"#,
            href = html_escape(url),
            label = html_escape(title),
            sub = html_escape(&host_display),
        ));
        if seen_hosts.len() >= 5 {
            break;
        }
    }
    let recent = if tiles.is_empty() {
        String::new()
    } else {
        format!(
            r#"<section class="section"><h2 class="section-title">继续阅读 · Continue reading</h2><div class="links" style="margin-bottom:14px;">{tiles}</div></section>"#
        )
    };
    let (greeting, date_line) = welcome_greeting_and_date();
    // 「<!-- greeting -->欢迎回来」整体替换：静态回退文案即替换目标（桌面同语义）。
    WELCOME_HTML
        .replace("<!-- greeting -->欢迎回来", greeting)
        .replace("<!-- greeting-date -->", &date_line)
        .replace("<!-- search-box -->", &search_box)
        .replace("<!-- recent-sites -->", &recent)
}

/// 当前 Unix 时间秒（系统时钟早于 epoch 时按 0 记）。
fn unix_seconds_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

/// epoch 天序 → 星期几索引（0 = 周日；1970-01-01 为周四）。
fn weekday_index(days: i64) -> usize {
    (days + 4).rem_euclid(7) as usize
}

/// epoch 天序 → 公历 (年, 月, 日)。Howard Hinnant `civil_from_days` 算法
///（桌面 pages.rs 移植副本，闰年/400 年周期精确）。
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let shifted = days + 719_468;
    let era = if shifted >= 0 { shifted } else { shifted - 146_096 } / 146_097;
    let day_of_era = shifted - era * 146_097;
    let year_of_era = (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 {
        month_index + 3
    } else {
        month_index - 9
    };
    (if month <= 2 { year + 1 } else { year }, month, day)
}

/// Unix 秒 → 本地日期的 epoch 天序 + 当地小时。Android 是 unix 平台，经
/// `libc::localtime_r` 取本地时区；宿主（Windows 测试）无 libc 依赖，回退 UTC
///（问候时段随时区差偏移，可接受降级——桌面 pages.rs 同一降级约定）。
#[cfg(target_os = "android")]
fn local_days_and_hour(secs: i64) -> (i64, u32) {
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    let time = secs as libc::time_t;
    // SAFETY：`tm` 指向本函数栈上有效内存；`localtime_r` 线程安全、不保留入参指针。
    unsafe {
        libc::localtime_r(&time, &mut tm);
    }
    let days = {
        // 桌面 pages.rs `days_from_civil` 移植副本（Howard Hinnant 算法）。
        let (year, month, day) = (tm.tm_year as i64 + 1900, tm.tm_mon as i64 + 1, tm.tm_mday as i64);
        let year = if month <= 2 { year - 1 } else { year };
        let era = if year >= 0 { year } else { year - 399 } / 400;
        let year_of_era = year - era * 400;
        let month_index = if month > 2 { month - 3 } else { month + 9 };
        let day_of_year = (153 * month_index + 2) / 5 + day - 1;
        let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
        era * 146_097 + day_of_era - 719_468
    };
    (days, tm.tm_hour.max(0) as u32)
}

#[cfg(not(target_os = "android"))]
fn local_days_and_hour(secs: i64) -> (i64, u32) {
    (secs.div_euclid(86_400), secs.rem_euclid(86_400).div_euclid(3600) as u32)
}

/// 欢迎页问候语 + 日期行（桌面 pages.rs `welcome_greeting_and_date` 移植副本）。
fn welcome_greeting_and_date() -> (&'static str, String) {
    let (days, hour) = local_days_and_hour(unix_seconds_now().min(i64::MAX as u64) as i64);
    let greeting = match hour {
        5..=10 => "早上好",
        11..=12 => "中午好",
        13..=17 => "下午好",
        _ => "晚上好",
    };
    let weekday = ["星期日", "星期一", "星期二", "星期三", "星期四", "星期五", "星期六"][weekday_index(days)];
    let (_, month, day) = civil_from_days(days);
    (greeting, format!("{month} 月 {day} 日 {weekday}"))
}

/// 设置 JSON 汇总（Android Settings 页数据面）：Android 可配子集（搜索引擎 /
/// 深色三态 / 页面缩放 / JS 开关 / 主页）。键与 `apply_settings_json` 的可
/// 接受键一致；引擎枚举以 `from_name`/`display_name` 回路对齐 UI。
#[cfg(target_os = "android")]
pub(crate) fn settings_json() -> Result<String, String> {
    use zero_browser_shell::ColorThemePreference;
    let guard = browser().lock().map_err(|_| "browser lock poisoned".to_string())?;
    let ab = guard.as_ref().ok_or("browser profile not loaded")?;
    let settings = ab.shell.settings();
    let value = json!({
        "searchEngine": settings.search_engine.display_name(),
        "colorTheme": match settings.color_theme {
            ColorThemePreference::Auto => "auto",
            ColorThemePreference::Light => "light",
            ColorThemePreference::Dark => "dark",
        },
        "pageZoom": settings.default_zoom,
        "javascriptEnabled": settings.javascript_enabled,
        "homeUrl": settings.home_url,
    });
    Ok(value.to_string())
}

/// 设置补丁：只覆盖 JSON 中出现的键，经 `BrowserShell::apply_settings` 生效
/// 并落盘（内部自动持久化 settings.json）；值域非法时静默忽略该键（与
/// `from_name` 的宽松解析一致）。
#[cfg(target_os = "android")]
pub(crate) fn apply_settings_json(json: &str) -> Result<(), String> {
    use zero_browser_shell::BrowserSettings;
    let value: Value = serde_json::from_str(json).map_err(|e| format!("invalid settings json: {e}"))?;
    let mut guard = browser().lock().map_err(|_| "browser lock poisoned".to_string())?;
    let ab = guard.as_mut().ok_or("browser profile not loaded")?;
    ab.shell.apply_settings(|settings| {
        if let Some(name) = value.get("searchEngine").and_then(Value::as_str) {
            if let Some(engine) = SearchEngine::from_name(name) {
                settings.search_engine = engine;
            }
        }
        if let Some(theme) = value.get("colorTheme").and_then(Value::as_str) {
            if let Some(pref) = zero_browser_shell::ColorThemePreference::from_name(theme) {
                settings.color_theme = pref;
            }
        }
        if let Some(zoom) = value.get("pageZoom").and_then(Value::as_f64) {
            settings.default_zoom =
                (zoom as f32).clamp(BrowserSettings::DEFAULT_ZOOM_MIN, BrowserSettings::DEFAULT_ZOOM_MAX);
        }
        if let Some(js) = value.get("javascriptEnabled").and_then(Value::as_bool) {
            settings.javascript_enabled = js;
        }
        if let Some(home) = value.get("homeUrl").and_then(Value::as_str) {
            settings.home_url = home.to_string();
        }
    });
    Ok(())
}

/// 设置页 JS 开关的 renderer 启动值（browser 未加载时默认允许）。
#[cfg(target_os = "android")]
pub(crate) fn javascript_enabled_setting() -> bool {
    browser()
        .lock()
        .ok()
        .and_then(|guard| guard.as_ref().map(|ab| ab.shell.settings().javascript_enabled))
        .unwrap_or(true)
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_leizm_zeroweb_NativeBridge_nativeGetSettingsJson(
    env: JNIEnv,
    _class: JClass,
) -> jstring {
    let json = settings_json().unwrap_or_else(|error| {
        tracing::warn!("settings json: {error}");
        "{}".to_string()
    });
    env.new_string(json)
        .map(|s| s.into_raw())
        .unwrap_or(std::ptr::null_mut())
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_leizm_zeroweb_NativeBridge_nativeApplySettingsJson(
    mut env: JNIEnv,
    _class: JClass,
    json: JString,
) -> jboolean {
    let Ok(java_str) = env.get_string(&json) else {
        return JNI_FALSE;
    };
    let Ok(text) = java_str.to_str() else {
        return JNI_FALSE;
    };
    let Ok(()) = apply_settings_json(text) else {
        return JNI_FALSE;
    };
    JNI_TRUE
}

#[cfg(test)]
mod tests {
    use super::{
        MAX_URL_BYTES, active_tab_url, can_go_back, can_go_forward, generate_welcome_html, internal_page_html,
        load_profile, navigate, new_tab, new_tab_with_url, normalize_url, snapshot,
    };
    use serde_json::Value;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::{Mutex, OnceLock};

    static SEQ: AtomicU64 = AtomicU64::new(0);

    /// BROWSER 是进程级单例：触状态的用例经进程级互斥串行（cargo 测试默认并行，
    /// load_profile 互相重置会串场；纯函数用例不受限）。
    fn state_lock() -> std::sync::MutexGuard<'static, ()> {
        static STATE_LOCK: OnceLock<Mutex<()>> = OnceLock::new();
        STATE_LOCK
            .get_or_init(|| Mutex::new(()))
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// 独立临时 profile：每次触状态用例开头调用，隔离彼此的 shell 状态。
    fn fresh_profile() {
        let root = std::env::temp_dir().join(format!(
            "zeroweb-facade-test-{}-{}",
            std::process::id(),
            SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&root).unwrap();
        load_profile(root.to_str().unwrap()).unwrap();
    }

    fn snapshot_json() -> Value {
        serde_json::from_str(&snapshot().unwrap()).unwrap()
    }

    /// 外部 intent URL 边界保持 http(s) 白名单（ACTION_VIEW 契约；地址栏输入
    /// 已改走 normalize_url 管线，不再受限）。
    #[test]
    fn external_intent_urls_remain_http_whitelisted() {
        let _guard = state_lock();
        fresh_profile();
        assert!(new_tab_with_url(" https://example.com ").is_ok());
        assert!(new_tab_with_url("zero://newtab").is_err());
        assert!(new_tab_with_url("").is_err());
        assert!(new_tab_with_url(&"x".repeat(MAX_URL_BYTES + 1)).is_err());
    }

    /// R2：地址栏归一管线端到端——裸词→搜索 URL、裸域名→补 scheme、zero:// 保留、
    /// 本机主机→http（每次导航后的活动标签 URL 为证）。
    #[test]
    fn navigate_pipeline_normalizes_bare_words_domains_and_zero_scheme() {
        let _guard = state_lock();
        fresh_profile();
        navigate("rust lang tutorial").unwrap();
        assert_eq!(
            active_tab_url().unwrap().as_deref(),
            Some("https://www.google.com/search?q=rust+lang+tutorial"),
            "裸词走搜索引擎兜底"
        );
        navigate("example.com").unwrap();
        assert_eq!(
            active_tab_url().unwrap().as_deref(),
            Some("https://example.com"),
            "裸公网域名补 https scheme"
        );
        navigate("zero://newtab").unwrap();
        assert_eq!(
            active_tab_url().unwrap().as_deref(),
            Some("zero://newtab"),
            "zero:// 原样保留"
        );
        navigate("localhost:18080").unwrap();
        assert_eq!(
            active_tab_url().unwrap().as_deref(),
            Some("http://localhost:18080"),
            "本机主机补 http scheme"
        );
        assert!(can_go_back().unwrap(), "多次导航后可后退");
        assert!(!can_go_forward().unwrap());
    }

    /// R4a：新标签记录 zero://newtab 初始导航（不推重复条目），导航栈翻转驱动
    /// canGoBack/canGoForward，启用态随快照暴露（MenuSheet 前进行数据源）。
    #[test]
    fn navigation_state_tracks_tab_stack_and_snapshot_exposes_it() {
        let _guard = state_lock();
        fresh_profile();
        // 新标签：初始条目 zero://newtab，后退/前进均不可用
        new_tab().unwrap();
        assert_eq!(active_tab_url().unwrap().as_deref(), Some("zero://newtab"));
        assert!(!can_go_back().unwrap());
        assert!(!can_go_forward().unwrap());
        // 用户导航：可后退、不可前进
        navigate("https://example.com/").unwrap();
        assert_eq!(active_tab_url().unwrap().as_deref(), Some("https://example.com/"));
        assert!(can_go_back().unwrap());
        assert!(!can_go_forward().unwrap());
        // 后退：回 zero://newtab，前进可用（初始条目不重复——栈长恰为 2）
        super::go_back().unwrap();
        assert_eq!(active_tab_url().unwrap().as_deref(), Some("zero://newtab"));
        assert!(!can_go_back().unwrap());
        assert!(can_go_forward().unwrap());
        let snap = snapshot_json();
        assert_eq!(snap["canGoBack"].as_bool(), Some(false));
        assert_eq!(snap["canGoForward"].as_bool(), Some(true));
        navigate("https://example.com/2").unwrap();
        let snap = snapshot_json();
        assert_eq!(snap["canGoBack"].as_bool(), Some(true));
        assert_eq!(snap["canGoForward"].as_bool(), Some(false));
    }

    /// R3：internal_page_html 路由——zero:// 生成欢迎页，http(s) 返回 None。
    #[test]
    fn internal_page_routes_zero_scheme_to_welcome_only() {
        let _guard = state_lock();
        fresh_profile();
        assert!(internal_page_html("https://example.com").unwrap().is_none());
        let html = internal_page_html("zero://newtab").unwrap().unwrap();
        assert!(html.contains("search-form"));
        assert!(html.contains("ZeroBrowser"), "保留模板 <title>");
    }

    /// R2：normalize_url 无 scheme 启发式表格（与桌面
    /// apps/browser/src/tests.rs `normalize_url_scheme_heuristics_table` 同源；
    /// 默认设置 Google 引擎，搜索回退期望与桌面一致）。纯函数，不触 BROWSER。
    #[test]
    fn normalize_url_scheme_heuristics_table_matches_desktop() {
        let root = std::env::temp_dir().join(format!(
            "zeroweb-facade-normalize-{}-{}",
            std::process::id(),
            SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&root).unwrap();
        let shell = zero_browser_shell::BrowserShell::load_profile(&zero_browser_shell::ProfilePaths::new(root));
        let cases = [
            // 已带 scheme 原样保留
            ("http://example.com/", "http://example.com/"),
            ("https://example.com", "https://example.com"),
            ("ftp://example.com/file", "ftp://example.com/file"),
            ("file:///tmp/index.html", "file:///tmp/index.html"),
            ("data:text/html,hi", "data:text/html,hi"),
            ("zero://settings", "zero://settings"),
            // view-source: 透传（导航入口拆解内层 URL）
            (
                "view-source:http://127.0.0.1:18080/page2.html",
                "view-source:http://127.0.0.1:18080/page2.html",
            ),
            // 回环/本机/私网主机 → http
            ("127.0.0.1", "http://127.0.0.1"),
            ("127.0.0.1:18080/index.html", "http://127.0.0.1:18080/index.html"),
            ("localhost", "http://localhost"),
            ("localhost:18080", "http://localhost:18080"),
            ("sub.localhost/x", "http://sub.localhost/x"),
            ("::1", "http://[::1]"),
            ("[::1]:8080/x", "http://[::1]:8080/x"),
            ("10.0.0.5:8000/app", "http://10.0.0.5:8000/app"),
            ("172.16.1.5", "http://172.16.1.5"),
            ("172.31.255.254", "http://172.31.255.254"),
            ("192.168.1.1/index.html", "http://192.168.1.1/index.html"),
            // 公网域名维持 https 升级
            ("example.com", "https://example.com"),
            ("example.com:8080/path", "https://example.com:8080/path"),
            ("172.32.0.1", "https://172.32.0.1"),
            // host:port（数字端口）是 URL 而非搜索词
            ("myserver:8080", "https://myserver:8080"),
            ("example.com:443", "https://example.com:443"),
            ("[::1]:8080", "http://[::1]:8080"),
            // 含空格的冒号查询维持搜索回退（端口启发式不得把「词 :数字」当 URL）
            ("meeting at 10:30", "https://www.google.com/search?q=meeting+at+10:30"),
            ("尺寸 16:9", "https://www.google.com/search?q=尺寸+16:9"),
            // 方括号 IPv6 残缺或带残渣维持搜索回退（不产出非法 URL）
            ("[::1]junk", "https://www.google.com/search?q=[::1]junk"),
            ("[::1]:abc", "https://www.google.com/search?q=[::1]:abc"),
            ("[::1junk", "https://www.google.com/search?q=[::1junk"),
            // 搜索回退维持现状
            ("hello world", "https://www.google.com/search?q=hello+world"),
            (
                "rust lang tutorial",
                "https://www.google.com/search?q=rust+lang+tutorial",
            ),
        ];
        for (input, expected) in cases {
            assert_eq!(normalize_url(input, &shell), expected, "input: {input}");
        }
    }

    /// R3：欢迎页 HTML 生成——搜索引擎表单、历史站点瓦片（host 去重、上限 5、
    /// 仅 http/https）、模板占位符全部替换。纯函数，不触 BROWSER。
    #[test]
    fn tmp_len_probe() {
        let root = std::env::temp_dir().join(format!("zw-tmp-probe-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let mut shell = zero_browser_shell::BrowserShell::load_profile(&zero_browser_shell::ProfilePaths::new(root));
        shell.history_mut().record("https://a.example/page", "A 示例");
        shell.history_mut().record("https://a.example/other", "A 重复 host");
        shell.history_mut().record("zero://newtab", "内部页不入瓦片");
        let html = generate_welcome_html(shell.history(), shell.settings().search_engine);
        eprintln!(
            "TMP_PROBE len={} a_example={} link_tile={} recent_section={} history_len={}",
            html.len(),
            html.matches("a.example").count(),
            html.matches("link-tile").count(),
            html.contains("section-title"),
            shell.history().len(),
        );
        let urls: Vec<String> = shell.history().iter().map(|e| e.url().to_string()).collect();
        eprintln!("TMP_URLS: {urls:?}");
        let idx = html.find("a.example").map(|i| i.saturating_sub(120)).unwrap_or(0);
        eprintln!("TMP_CONTEXT: {}", &html[idx..(idx + 260).min(html.len())]);
    }

    #[test]
    fn welcome_html_injects_search_form_recent_sites_and_greeting() {
        let root = std::env::temp_dir().join(format!(
            "zeroweb-facade-welcome-{}-{}",
            std::process::id(),
            SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&root).unwrap();
        let mut shell = zero_browser_shell::BrowserShell::load_profile(&zero_browser_shell::ProfilePaths::new(root));
        shell.history_mut().record("https://a.example/page", "A 示例");
        shell.history_mut().record("https://a.example/other", "A 重复 host");
        shell.history_mut().record("zero://newtab", "内部页不入瓦片");
        let html = generate_welcome_html(shell.history(), shell.settings().search_engine);
        // 搜索框以当前引擎为 action（默认 Bing，2026-12-26 起）
        assert!(html.contains(r#"<form class="search-form" action="https://www.bing.com/search" method="get">"#));
        // 同 host 去重：a.example 只注入最新一条（完整 URL href）；zero:// 历史不入瓦片
        assert_eq!(html.matches(r#"href="https://a.example/"#).count(), 1);
        assert!(
            !html.contains(r#"href="zero://newtab""#),
            "zero:// 历史不入瓦片：{html}"
        );
        // 模板占位符全部替换完成；静态示例磁贴（Rust/GitHub/Settings 等）已随
        // 模板重构移除——仅剩动态注入的瓦片（2026-12-26）
        assert!(!html.contains("<!-- greeting -->"));
        assert!(!html.contains("<!-- greeting-date -->"));
        assert!(!html.contains("<!-- search-box -->"));
        assert!(!html.contains("<!-- recent-sites -->"));
        assert!(
            !html.contains("rust-lang.org"),
            "模板静态示例磁贴已移除，不应残留：{html}"
        );
        // 问候语为四时段文案之一
        assert!(
            ["早上好", "中午好", "下午好", "晚上好"]
                .iter()
                .any(|greeting| html.contains(greeting)),
            "缺少时段问候：{html}"
        );
        // 超过 5 个 host 时注入区截断到 5 个瓦片（模板默认快捷方式不计入）
        for i in 0..8 {
            shell
                .history_mut()
                .record(&format!("https://site{i}.example/"), &format!("站点{i}"));
        }
        let html = generate_welcome_html(shell.history(), shell.settings().search_engine);
        assert_eq!(
            html.matches(r#"<span class="link-sub">site"#).count(),
            5,
            "瓦片按 host 去重后截断到 5 个"
        );
        // 最新在前：site7..site3 入选，更早的 site2 及以前被截断
        assert!(html.contains("site7.example"));
        assert!(!html.contains("site2.example"), "第 6 个起截断");
    }

    /// 槽分配/LRU/回收全链：单函数串行执行——BROWSER 是进程级单例，避免并行互踩。
    #[test]
    fn renderer_slots_assign_evict_lru_and_release() {
        let _guard = state_lock();
        use super::{
            RENDERER_SLOT_COUNT, active_tab_slot, assign_active_tab_slot, new_tab_with_url, record_download,
            release_tab_slot, select_tab, snapshot, touch_active_tab_slot,
        };

        let root = std::env::temp_dir().join(format!(
            "zeroweb-facade-slot-test-{}-{}",
            std::process::id(),
            SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&root).unwrap();
        load_profile(root.to_str().unwrap()).unwrap();

        let active_tab = || {
            let snap: Value = serde_json::from_str(&snapshot().unwrap()).unwrap();
            snap["activeTabId"].as_u64().unwrap()
        };

        // 无标签渲染需求时查询为空
        assert_eq!(active_tab_slot().unwrap(), None);

        // 建满 8 个带 URL 的标签：依次占用槽 0-7
        let mut tabs = Vec::new();
        for i in 0..RENDERER_SLOT_COUNT {
            new_tab_with_url(&format!("https://example.com/{i}")).unwrap();
            let (slot, evicted) = assign_active_tab_slot().unwrap();
            assert_eq!(slot, i);
            assert_eq!(evicted, None);
            tabs.push(active_tab());
        }

        // 快照按标签暴露渲染槽（多标签缩略图数据源，M4 切片 8）
        let snap: Value = serde_json::from_str(&snapshot().unwrap()).unwrap();
        for (i, tab_id) in tabs.iter().enumerate() {
            let entry = snap["tabs"]
                .as_array()
                .unwrap()
                .iter()
                .find(|tab| tab["id"].as_u64() == Some(*tab_id))
                .unwrap();
            assert_eq!(entry["rendererSlot"].as_u64(), Some(i as u64));
        }

        // 触碰槽 0 的租户（模拟用户切回第一个标签），再建第 9 个标签：
        // LRU 逐出应命中槽 1（最久未用），而非刚触碰的槽 0
        select_tab(tabs[0]).unwrap();
        assert_eq!(touch_active_tab_slot().unwrap(), Some(0));
        new_tab_with_url("https://example.com/9").unwrap();
        let (slot, evicted) = assign_active_tab_slot().unwrap();
        assert_eq!(slot, 1, "LRU 应逐出最久未用的槽 1");
        assert_eq!(evicted, Some(tabs[1]), "被逐租户应是槽 1 原标签");
        assert_eq!(active_tab_slot().unwrap(), Some(1));

        // 关闭当前标签：回收其槽
        let current = active_tab();
        release_tab_slot(current).unwrap();
        assert_eq!(active_tab_slot().unwrap(), None, "新活动标签尚未分配槽");

        // 下载记录：落盘 + 完成态进快照（FR-006 browser 进程接管）
        let body = b"zeroweb download payload";
        record_download("https://example.com/report.pdf", "report.pdf", body).unwrap();
        let snap: Value = serde_json::from_str(&snapshot().unwrap()).unwrap();
        assert_eq!(snap["downloadCount"].as_u64().unwrap(), 1);
        let entry = &snap["downloads"][0];
        assert_eq!(entry["filename"].as_str().unwrap(), "report.pdf");
        assert_eq!(entry["state"].as_str().unwrap(), "Completed");
        assert_eq!(entry["totalBytes"].as_u64().unwrap(), body.len() as u64);
        let stored =
            std::fs::read(root.join(format!("downloads/{}-report.pdf", entry["id"].as_u64().unwrap()))).unwrap();
        assert_eq!(stored, body);
    }
}
