package com.leizm.zeroweb

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.graphics.Bitmap
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.ServiceConnection
import android.os.Bundle
import android.os.IBinder
import android.os.ParcelFileDescriptor
import android.text.InputType
import android.view.View
import android.view.inputmethod.BaseInputConnection
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputConnection
import android.view.inputmethod.InputMethodManager
import androidx.activity.ComponentActivity
import androidx.activity.OnBackPressedCallback
import androidx.activity.compose.setContent
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.core.content.FileProvider
import androidx.lifecycle.lifecycleScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import com.leizm.zeroweb.ui.screens.BrowserScreen
import com.leizm.zeroweb.ui.theme.ZeroWebTheme
import java.io.File
import java.nio.ByteBuffer

/** 标签缩略图缩放目标宽（像素）：56dp @2x，缓存体量与解码成本折中。 */
private const val TAB_THUMB_WIDTH_PX = 112

/** 标签缩略图 LRU 上限（张）：93+ 标签场景缩略图无界累积治理——超限淘汰最旧，
 *  概览超限卡显示骨架占位（Chrome tab 休眠同款语义）。 */
private const val TAB_THUMBNAIL_LIMIT = 12

/** 下载通知渠道/Tag（FR-006）：渠道在 onCreate 幂等创建，通知按 Tag 固定复用。 */
private const val DOWNLOAD_NOTIFICATION_CHANNEL = "downloads"
private const val DOWNLOAD_NOTIFICATION_TAG = "downloads"

/** 下载打开/导出的 MIME 推断：常见类型白名单，未知类型走通用二进制。 */
private fun mimeFor(filename: String): String = when (filename.substringAfterLast('.', "").lowercase()) {
    "pdf" -> "application/pdf"
    "png" -> "image/png"
    "jpg", "jpeg" -> "image/jpeg"
    "gif" -> "image/gif"
    "webp" -> "image/webp"
    "svg" -> "image/svg+xml"
    "txt" -> "text/plain"
    "html", "htm" -> "text/html"
    "json" -> "application/json"
    "mp4" -> "video/mp4"
    "mp3" -> "audio/mpeg"
    "zip" -> "application/zip"
    else -> "application/octet-stream"
}

/** Android launcher Activity for the ZeroWeb browser process. */
class MainActivity : ComponentActivity() {
    private val serviceConnections = mutableListOf<ServiceConnection>()
    private var rendererSocket: ParcelFileDescriptor? = null
    private var rendererConnection: ServiceConnection? = null
    /** 已连接的隔离角色集合（按服务类去重）：rebind/断线都正确移除，避免计数漂移卡在 starting。 */
    private var connectedRoles by mutableStateOf<Set<Class<out Service>>>(emptySet())
    private val readyServiceCount: Int
        get() = connectedRoles.size
    private var rendererConnectionRole: Class<out Service>? = null

    /** 待补导航的 URL：槽重绑 attach 完成后消费（断连/换槽恢复）。 */
    private var pendingRestoreUrl: String? = null
    /** 恢复尝试节流：单标签连续 3 次未成功即停，防止 renderer 反复死亡引发循环重绑。 */
    private var restoreAttempts = 0
    /** 恢复挂起的自动重试（Chrome 切回即自动重载语义）：3s 间隔、上限 12 次
     *  （快速连发新标签会耗尽同步 rebind 额度，12×3s≈36s 覆盖 LRU 重绑窗口），
     *  超限停止并保留横幅由用户手动触发。用户主动导航/attach 成功时归零。 */
    private var restoreAutoRetries = 0
    private val restoreRetryHandler = android.os.Handler(android.os.Looper.getMainLooper())
    private val restoreRetryRunnable = Runnable {
        if (pendingRestoreUrl != null && restoreAutoRetries < 12) {
            restoreAutoRetries += 1
            android.util.Log.i("ZeroWebRole", "auto retry renderer restore #$restoreAutoRetries")
            restoreAttempts = 0
            restoreActiveTabRenderer()
        }
    }

    private fun scheduleRestoreRetry() {
        restoreRetryHandler.removeCallbacks(restoreRetryRunnable)
        restoreRetryHandler.postDelayed(restoreRetryRunnable, 3000)
    }

    private fun cancelRestoreRetry() {
        restoreRetryHandler.removeCallbacks(restoreRetryRunnable)
        restoreAutoRetries = 0
    }
    /** 正在绑定中的 renderer 槽号（onServiceConnected 到达前防重复触发 rebind）。 */
    private var pendingRendererBindSlot: Int? = null

    /** RFC §6.3：8 个 renderer Service 槽位类，下标即槽号（RendererServiceN = 槽 N）。 */
    private val rendererServiceClasses =
        listOf(
            RendererService0::class.java, RendererService1::class.java, RendererService2::class.java,
            RendererService3::class.java, RendererService4::class.java, RendererService5::class.java,
            RendererService6::class.java, RendererService7::class.java,
        )
    private var browserState by mutableStateOf(BrowserSnapshot.empty())
    private var browserError by mutableStateOf<String?>(null)
    private var compositorPreview by mutableStateOf<Bitmap?>(null)
    private var rendererPreview by mutableStateOf<Bitmap?>(null)
    private var compositorAttached = false
    /** 帧轮询状态（帧到达事件驱动）：当前槽 / 已消费版本号 / 轮询协程。 */
    private var framePollSlot = -1
    private var framePollVersion = -1L
    private var framePollJob: kotlinx.coroutines.Job? = null
    /** 页面 IME 托管视图（预览下方 1dp 隐形槽），键盘开关时接管软键盘。 */
    private var pageInputView: PageInputView? = null
    private var keyboardRequested by mutableStateOf(false)
    /** 页面加载指示（UI 瞬态）：navigate 成功置位，页面帧取回后清除；驱动地址药丸 2dp 进度条。 */
    private var pageLoading by mutableStateOf(false)
    /** 活动标签滚动偏移（native 同步；页首 ≤0 时才允许下拉刷新——项 3 手势门控）。 */
    private var pageScrollY by mutableStateOf(0f)
    /** 已下发但尚未反映在当前预览帧里的滚动量（设备 px）：切换预览时按帧补偿平移，
     * 手指/惯性滚动即时跟手，不等合成器回帧（Chrome 级跟手性）。 */
    private var pagePreviewOffset by mutableStateOf(0f)
    /** Compose 实测页面可见内容区物理尺寸（宽×高）；未测得前按 display 兜底。 */
    private var pageContentSize: Pair<Int, Int>? = null
    /** 非活动标签缩略图缓存（tabId → 缩放后小图；活动标签走大预览，被逐标签无帧）。 */
    private val tabThumbnails = mutableStateMapOf<Long, ImageBitmap>()
    /** 已通知/见过的最大下载 id 水位线（0 = 尚未立基线，首次快照只立线不通知）。 */
    private var notifiedDownloadId = 0L
    /** 正在导出的下载条目：CreateDocument 选择器返回后消费。 */
    private var pendingExportDownload: BrowserDownload? = null
    private val exportLauncher =
        registerForActivityResult(ActivityResultContracts.CreateDocument("*/*")) { uri ->
            val entry = pendingExportDownload
            pendingExportDownload = null
            if (uri != null && entry != null) exportDownloadTo(entry, uri)
        }

    /** 深色三态覆盖（设置页 colorTheme："light"/"dark"/null=跟随系统）。 */
    private var themeOverride by androidx.compose.runtime.mutableStateOf<String?>(null)

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        createDownloadNotificationChannel()
        loadBrowserProfile()
        themeOverride = readThemeOverride()
        pushColorScheme()
        handleExternalIntent(intent)
        onBackPressedDispatcher.addCallback(this, object : OnBackPressedCallback(true) {
            override fun handleOnBackPressed() {
                if (NativeBridge.nativeGoBack()) {
                    refreshBrowserSnapshot()
                    return
                }
                isEnabled = false
                onBackPressedDispatcher.onBackPressed()
            }
        })
        bindBootstrapRoles()
        setContent {
            ZeroWebTheme(
                darkTheme = when (themeOverride) {
                    "dark" -> true
                    "light" -> false
                    else -> androidx.compose.foundation.isSystemInDarkTheme()
                },
            ) {
                BrowserScreen(
                    snapshot = browserState,
                    error = browserError,
                    readyServiceCount = readyServiceCount,
                    nativeVersion = NativeBridge.nativeVersion(),
                    isLoading = pageLoading,
                    rendererPreview = rendererPreview,
                    keyboardRequested = keyboardRequested,
                    tabThumbnails = tabThumbnails,
                    onNavigate = ::navigate,
                    onGoBack = {
                        NativeBridge.nativeGoBack()
                        refreshBrowserSnapshot()
                    },
                    onHome = ::openHome,
                    onGoForward = ::goForward,
                    onReload = ::reloadActiveTab,
                    onNewTab = ::newTab,
                    pageScrollY = pageScrollY,
                    pagePreviewOffset = pagePreviewOffset,
                    onRestoreClosedTab = ::restoreClosedTab,
                    onSelectTab = ::selectTab,
                    onCloseTab = ::closeTab,
                    onToggleBookmark = ::toggleBookmark,
                    onRemoveBookmark = ::removeBookmark,
                    onClearHistory = ::clearHistory,
                    onPageScroll = ::scrollPage,
                    onPageTap = ::pageTap,
                    onPageViewportSizeChanged = ::updatePageViewportSize,
                    onToggleKeyboard = ::toggleKeyboard,
                    onPageInputViewCreated = ::registerPageInputView,
                    onExportDownload = ::startExportDownload,
                    onOpenDownload = ::openDownload,
                )
            }
        }
    }

    override fun onDestroy() {
        rendererSocket?.close()
        rendererSocket = null
        serviceConnections.forEach(::unbindService)
        serviceConnections.clear()
        super.onDestroy()
    }

    override fun onConfigurationChanged(newConfig: android.content.res.Configuration) {
        super.onConfigurationChanged(newConfig)
        // 系统深浅色切换（uimode）：同步 renderer 的 prefers-color-scheme（P2，
        // 桌面 tab_manager.set_color_scheme 的 Android 对应面）
        pushColorScheme(newConfig)
    }

    /** 设置页修改深色三态后，onResume 重新读取并同步 native 与 Compose 主题。 */
    override fun onResume() {
        super.onResume()
        val newOverride = runCatching {
            org.json.JSONObject(NativeBridge.nativeGetSettingsJson())
                .optString("colorTheme", "auto")
                .takeIf { it == "light" || it == "dark" }
        }.getOrNull()
        if (newOverride != themeOverride) {
            themeOverride = newOverride
            pushColorScheme()
        }
    }

    /** 上报当前 uimode 深浅色到 native（广播到所有已附着 renderer 槽）。设置页
     * 深色三态覆盖系统值（light/dark 固定，auto 跟随系统）。 */
    private fun pushColorScheme(config: android.content.res.Configuration = resources.configuration) {
        val dark = when (themeOverride) {
            "dark" -> true
            "light" -> false
            else -> (config.uiMode and android.content.res.Configuration.UI_MODE_NIGHT_MASK) ==
                android.content.res.Configuration.UI_MODE_NIGHT_YES
        }
        NativeBridge.nativeSetColorScheme(dark)
    }

    /** 从设置 JSON 读深色三态（profile 未加载/解析失败时 null=跟随系统）。 */
    private fun readThemeOverride(): String? =
        runCatching {
            org.json.JSONObject(NativeBridge.nativeGetSettingsJson())
                .optString("colorTheme", "auto")
                .takeIf { it == "light" || it == "dark" }
        }.getOrNull()

    private fun bindBootstrapRoles() {
        listOf(
            RendererService0::class.java,
            CompositorService::class.java,
            ImageDecoderService::class.java,
        ).forEach(::bindRole)
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        handleExternalIntent(intent)
    }

    private fun loadBrowserProfile() {
        applySnapshot(NativeBridge.nativeLoadProfile(filesDir.resolve("profile").absolutePath))
        restoreActiveTabRenderer()
    }

    private fun handleExternalIntent(intent: Intent?) {
        if (intent?.action != Intent.ACTION_VIEW) return
        val url = intent.data?.toString() ?: return
        if (url.length > 16 * 1024) {
            browserError = getString(R.string.error_external_url_too_long)
            return
        }
        if (NativeBridge.nativeNewTabWithUrl(url)) {
            refreshBrowserSnapshot()
            restoreActiveTabRenderer()
        } else {
            browserError = getString(R.string.error_external_url_scheme)
        }
    }

    private fun refreshBrowserSnapshot() {
        applySnapshot(NativeBridge.nativeBrowserSnapshot())
    }

    private fun navigate(url: String) {
        if (NativeBridge.nativeNavigate(url)) {
            pageLoading = true
            restoreAttempts = 0
            cancelRestoreRetry()
            pendingRestoreUrl = null
            refreshBrowserSnapshot()
            syncPageScrollY()
            refreshRendererPreview()
        } else {
            refreshBrowserSnapshot()
            val slot = browserState?.activeRendererSlot
            if (NativeBridge.nativeRendererLinked() && slot != null &&
                !NativeBridge.nativeIsRendererAttached(slot)
            ) {
                // 渲染进程死亡/LRU 换槽后该槽未附着：按快照指示重绑对应槽，
                // attach 完成后补导航本次目标 URL。
                pendingRestoreUrl = url
                rebindRenderer(slot)
                browserError = getString(R.string.error_renderer_restoring)
                scheduleRestoreRetry()
            } else {
                browserError = getString(R.string.error_invalid_url)
            }
        }
    }

    /**
     * 活动标签渲染恢复（LRU 逐出切回/启动恢复/外部intent新标签）：有 URL 而无附着槽
     * 时走恢复装载口（nativeLoadActiveTab，不推重复历史条目），失败则按快照指示重绑
     * 并挂起补装载。
     */
    private fun restoreActiveTabRenderer() {
        val snapshot = browserState ?: return
        val url = snapshot.tabs.firstOrNull { it.id == snapshot.activeTabId }?.url ?: return
        if (!NativeBridge.nativeRendererLinked()) {
            // 冷启动竞态：loadProfile 先于 renderer 服务连接执行（onCreate 顺序），
            // 恢复装载挂起到 attachRendererIfReady 补做；否则地址栏已显示恢复 URL
            // 而页面不装载（2026-12-26 恢复同步修复）。
            pendingRestoreUrl = url
            scheduleRestoreRetry()
            return
        }
        val slot = snapshot.activeRendererSlot
        if (slot != null && NativeBridge.nativeIsRendererAttached(slot)) {
            // 槽在：有帧直接刷新预览；无帧（attach 后从未加载本标签内容）补装载
            if (rendererPreview == null) loadActiveTab() else refreshRendererPreview()
            return
        }
        if (restoreAttempts >= 3) {
            android.util.Log.e("ZeroWebRole", "renderer restore exceeded attempts")
            // 同 rebindRenderer：同步额度耗尽后挂起态由自动重试兜底续试。
            scheduleRestoreRetry()
            return
        }
        if (NativeBridge.nativeLoadActiveTab()) {
            pageLoading = true
            refreshRendererPreview()
            return
        }
        refreshBrowserSnapshot()
        val newSlot = browserState?.activeRendererSlot
        if (newSlot != null && !NativeBridge.nativeIsRendererAttached(newSlot)) {
            pendingRestoreUrl = url
            if (pendingRendererBindSlot == newSlot) {
                android.util.Log.i("ZeroWebRole", "restore pending bind of slot $newSlot")
            } else {
                rebindRenderer(newSlot)
            }
            scheduleRestoreRetry()
        }
    }

    /**
     * 恢复装载（R4a）：活动标签当前 URL 重发 renderer，shell 侧不新增历史条目——
     * attach 补装载/断连恢复/撤销恢复共用；与用户输入导航（navigate）分流。
     */
    private fun loadActiveTab() {
        if (NativeBridge.nativeLoadActiveTab()) {
            pageLoading = true
            refreshRendererPreview()
        } else {
            refreshRendererPreview()
        }
    }

    /** 底栏主页键：导航到设置的主页 URL（空/缺失回落新标签欢迎页）。 */
    private fun openHome() {
        val home = runCatching {
            org.json.JSONObject(NativeBridge.nativeGetSettingsJson()).optString("homeUrl", "")
        }.getOrDefault("").trim()
        if (home.isEmpty() || home == "zero://newtab") {
            newTab()
        } else {
            navigate(home)
        }
    }

    private fun newTab() {
        if (NativeBridge.nativeNewTab()) {
            refreshBrowserSnapshot()
            // 新标签 renderer 装载：槽位在则补装载（nativeLoadActiveTab 不推
            // 重复历史），LRU 换槽则挂起补做——否则 compositor 停留上一标签
            // 旧帧、地址栏已切新标签（2026-12-26 fuzz A4 探索发现）。
            restoreActiveTabRenderer()
        }
    }

    /** 概览「撤销关闭」恢复：以原 URL 新建标签并恢复渲染（不恢复历史栈）。 */
    private fun restoreClosedTab(url: String) {
        if (NativeBridge.nativeNewTabWithUrl(url)) {
            refreshBrowserSnapshot()
            restoreActiveTabRenderer()
        }
    }

    private fun selectTab(id: Long) {
        if (NativeBridge.nativeSelectTab(id)) {
            restoreAttempts = 0
            refreshBrowserSnapshot()
            restoreActiveTabRenderer()
            syncPageScrollY()
        }
    }

    /** 刷新（地址药丸刷新键/下拉刷新）：重载当前 URL 不推重复历史条目（桌面 refresh 同语义）。 */
    private fun reloadActiveTab() {
        if (NativeBridge.nativeLoadActiveTab()) {
            pageLoading = true
            refreshRendererPreview()
        }
        refreshBrowserSnapshot()
    }

    /** 缩略图 LRU 插入序（上限 12 张≈1.3MB）：93+ 标签场景缩略图无界累积治理
     *  （2026-12-27 主进程内存优化——概览超限卡显示骨架占位，Chrome tab 休眠同款）。 */
    private val tabThumbnailOrder = ArrayDeque<Long>()

    private fun recordThumbnailUse(id: Long) {
        tabThumbnailOrder.remove(id)
        tabThumbnailOrder.addLast(id)
        while (tabThumbnailOrder.size > TAB_THUMBNAIL_LIMIT) {
            val oldest = tabThumbnailOrder.removeFirstOrNull() ?: break
            tabThumbnails.remove(oldest)
        }
    }

    /** 同步活动标签滚动偏移（导航/切标签/滚动后调用；驱动下拉刷新门控）。 */
    private fun syncPageScrollY() {
        pageScrollY = if (NativeBridge.nativeRendererLinked()) NativeBridge.nativePageScrollY() else 0f
    }

    private fun closeTab(id: Long) {
        if (NativeBridge.nativeCloseTab(id)) refreshBrowserSnapshot()
    }

    private fun toggleBookmark() {
        if (NativeBridge.nativeToggleBookmark()) refreshBrowserSnapshot()
    }

    private fun goBack() {
        if (NativeBridge.nativeGoBack()) refreshBrowserSnapshot()
    }

    private fun goForward() {
        if (NativeBridge.nativeGoForward()) refreshBrowserSnapshot()
    }

    private fun removeBookmark(url: String) {
        if (NativeBridge.nativeRemoveBookmark(url)) refreshBrowserSnapshot()
    }

    private fun clearHistory() {
        if (NativeBridge.nativeClearHistory()) refreshBrowserSnapshot()
    }

    private fun applySnapshot(rawSnapshot: String) {
        runCatching { BrowserSnapshot.fromJson(rawSnapshot) }
            .onSuccess {
                browserState = it
                browserError = null
                refreshTabThumbnails()
                notifyNewDownloads(it)
            }
            .onFailure { browserError = it.message ?: getString(R.string.error_snapshot_unreadable) }
    }

    /**
     * 非活动标签缩略图刷新（M4 切片 8）：后台标签帧在其非活动期间不变，故每标签
     * 只解码一次并缩放缓存；活动标签走大预览，被逐/关闭标签条目随快照清理。
     */
    private fun refreshTabThumbnails() {
        val snapshot = browserState ?: return
        val seen = mutableSetOf<Long>()
        snapshot.tabs.forEach { tab ->
            val slot = tab.rendererSlot
            if (tab.id != snapshot.activeTabId && slot != null && !tabThumbnails.containsKey(tab.id)) {
                latestPageBitmap(slot)?.let { full ->
                    val scale = TAB_THUMB_WIDTH_PX.toFloat() / full.width
                    val thumb =
                        Bitmap.createScaledBitmap(full, TAB_THUMB_WIDTH_PX, (full.height * scale).toInt().coerceAtLeast(1), true)
                    tabThumbnails[tab.id] = thumb.asImageBitmap()
                    recordThumbnailUse(tab.id)
                }
            }
            if (tab.id != snapshot.activeTabId) seen += tab.id
        }
        tabThumbnails.keys.removeAll { id -> id !in seen }
        tabThumbnailOrder.removeAll { id -> id !in seen }
    }

    private fun bindRole(roleService: Class<out Service>) {
        val connection = object : ServiceConnection {
            override fun onServiceConnected(name: ComponentName, service: IBinder) {
                connectedRoles = connectedRoles + roleService
                if (roleService in rendererServiceClasses) {
                    pendingRendererBindSlot = null
                }
                if (roleService in rendererServiceClasses && NativeBridge.nativeRendererLinked()) {
                    val sockets = ParcelFileDescriptor.createSocketPair()
                    IRoleService.Stub.asInterface(service).start(sockets[1])
                    rendererSocket = sockets[0]
                    android.util.Log.i("ZeroWebRole", "renderer socket connected")
                    attachRendererIfReady()
                }
                if (roleService == ImageDecoderService::class.java) {
                    val sockets = ParcelFileDescriptor.createSocketPair()
                    IRoleService.Stub.asInterface(service).start(sockets[1])
                    Thread {
                        if (NativeBridge.nativeProbeDecoder(sockets[0].detachFd())) {
                            android.util.Log.i("ZeroWebRole", "decoder probe succeeded")
                        } else {
                            android.util.Log.e("ZeroWebRole", "decoder probe failed")
                        }
                    }.start()
                }
                if (roleService == CompositorService::class.java) {
                    val sockets = ParcelFileDescriptor.createSocketPair()
                    IRoleService.Stub.asInterface(service).start(sockets[1])
                    if (NativeBridge.nativeAttachCompositor(sockets[0].detachFd(), 2, 2)) {
                        compositorAttached = true
                        compositorPreview = NativeBridge.nativeCompositorTestFrame(2, 2)?.toBitmap(2, 2)
                        android.util.Log.i("ZeroWebRole", "compositor bridge ready")
                        attachRendererIfReady()
                    } else {
                        android.util.Log.e("ZeroWebRole", "compositor bridge rejected")
                    }
                }
            }

            override fun onServiceDisconnected(name: ComponentName) {
                connectedRoles = connectedRoles - roleService
                if (roleService == CompositorService::class.java) {
                    // compositor 进程死亡（renderer/compositor death 处理，RFC M3，
                    // 对称于 renderer 断连恢复）：作废本地附着标记并清除 native 僵尸
                    // transport，让 BIND_AUTO_CREATE 重启后的 onServiceConnected
                    // 重新走 attach 协议，不退回进程内执行。
                    compositorAttached = false
                    NativeBridge.nativeDetachCompositor()
                    android.util.Log.w("ZeroWebRole", "compositor service disconnected; native transport detached")
                }
            }
        }
        serviceConnections += connection
        val rendererSlotIndex = rendererServiceClasses.indexOf(roleService)
        if (rendererSlotIndex >= 0) {
            rendererConnection = connection
            rendererConnectionRole = roleService
            pendingRendererBindSlot = rendererSlotIndex
        }
        // BIND_IMPORTANT：前台期间把渲染进程优先级提到与主进程同级（Chrome 的
        // SandboxedProcessService 同款保活思路）——荣耀 fmps 后台管理此前会在
        // 切后台数秒内杀掉仅 BIND_AUTO_CREATE 的渲染进程。
        bindService(Intent(this, roleService), connection, Context.BIND_AUTO_CREATE or Context.BIND_IMPORTANT)
    }

    /** renderer 断连/换槽后的重绑：关旧 socket、解绑旧连接、按槽重新走 bind → socketpair → attach。 */
    private fun rebindRenderer(slot: Int) {
        if (restoreAttempts >= 3) {
            android.util.Log.e("ZeroWebRole", "renderer rebind exceeded attempts for slot $slot")
            browserError = getString(R.string.error_renderer_restore_failed)
            // 快速连发场景（连续 + 新标签）会耗尽同步重试额度——挂起态交给
            // 自动重试兜底（3s 间隔重置 attempts 续试，上限 5 次）。
            scheduleRestoreRetry()
            return
        }
        restoreAttempts += 1
        rendererSocket?.close()
        rendererSocket = null
        rendererConnection?.let { connection ->
            unbindService(connection)
            serviceConnections.remove(connection)
        }
        rendererConnectionRole?.let { role -> connectedRoles = connectedRoles - role }
        rendererConnectionRole = null
        rendererConnection = null
        bindRole(rendererServiceClasses[slot])
    }

    /**
     * 页面视口（CSS 宽、高、密度）：按真实 display 推算（M3 切片 5）——CSS 宽取物理宽
     * /density 并夹在移动端典型区间，高按屏幕纵横比推算；帧像素 = css × density。
     * 单边上限 2560：1080×2400@2.625 下长边 2397 < 2560，不再降密度（文字锐度 =
     * 1:1 物理像素；2026-12-25 起，此前 1280 钳制致帧上屏放大插值发虚）。协议/合成
     * 帧硬上界 4096（lib.rs MAX_COMPOSITOR_SURFACE_DIMENSION）、IPC 帧 64MB——
     * 1079×2397×4 ≈ 10.3MB RGBA/帧（峰值含 compositor 缓存/序列化约 2-3 份）。
     * 设置页"页面缩放"（default_zoom）乘进 density：CSS 视口按 1/zoom 缩小（内容
     * 等比放大，Chrome 移动版缩放语义），帧像素上限不变。
     */
    private fun computePageViewport(): Triple<Int, Int, Float> {
        val metrics = resources.displayMetrics
        val displayWidthPx = metrics.widthPixels.coerceAtLeast(1)
        val displayHeightPx = metrics.heightPixels.coerceAtLeast(1)
        // 视口按可见内容区实测尺寸（地址栏/底栏/边距之外）计算：帧宽高比与内容 Box
        // 一致，滚到底时文档底界正好贴住内容区底部，不会被底栏裁掉一截。Compose
        // 尚未测得时按整屏兜底，测得后 nativeSetViewport 更新并触发重排。
        val (widthPx, heightPx) = pageContentSize ?: (displayWidthPx to displayHeightPx)
        val zoom = readPageZoom()
        val cssWidth = (widthPx / metrics.density / zoom).coerceIn(320f, 480f)
        val cssHeight = (cssWidth * heightPx / widthPx).coerceIn(320f, 1024f)
        val density = minOf(metrics.density * zoom, 2560f / cssWidth, 2560f / cssHeight).coerceIn(1f, 3f)
        return Triple(cssWidth.toInt(), cssHeight.toInt(), density)
    }

    /** Compose 页面可见内容区尺寸回调（物理像素）：更新活动渲染槽视口并触发重排。 */
    private fun updatePageViewportSize(widthPx: Int, heightPx: Int) {
        if (widthPx <= 0 || heightPx <= 0) return
        val next = widthPx to heightPx
        if (pageContentSize == next) return
        pageContentSize = next
        val slot = browserState?.activeRendererSlot ?: return
        if (!NativeBridge.nativeIsRendererAttached(slot)) return
        val (cssWidth, cssHeight, density) = computePageViewport()
        android.util.Log.i(
            "ZeroWebRole",
            "page viewport update slot=$slot px=${widthPx}x$heightPx css=${cssWidth}x$cssHeight density=$density",
        )
        NativeBridge.nativeSetViewport(slot, cssWidth, cssHeight, density)
    }

    /** 设置页"页面缩放"（default_zoom，0.25–5.0；读不到时 1.0）。 */
    private fun readPageZoom(): Float = runCatching {
        org.json.JSONObject(NativeBridge.nativeGetSettingsJson())
            .optDouble("pageZoom", 1.0)
            .toFloat()
            .coerceIn(0.25f, 5f)
    }.getOrDefault(1f)

    private fun attachRendererIfReady() {
        val socket = rendererSocket ?: return
        // attach 目标槽 = 快照指示的活动标签槽（缺省 0 兼容启动早期无快照）
        val slot = browserState?.activeRendererSlot ?: 0
        val (cssWidth, cssHeight, density) = computePageViewport()
        if (!compositorAttached ||
            !NativeBridge.nativeAttachRenderer(slot, socket.detachFd(), cssWidth, cssHeight, density)
        ) {
            return
        }
        rendererSocket = null
        // 恢复装载成功即清恢复横幅与挂起的自动重试（横幅此前无人清除会常驻）
        cancelRestoreRetry()
        // 断连/换槽恢复链：attach 完成即补装载被挂起的 URL（shell 侧已记账，走
        // 恢复装载口不推重复条目；如为空则刷新预览）。恢复完成即清"渲染进程恢复中"
        // 横幅——此前 browserError 一旦设置无人清除，横幅常驻（2026-12-26 真机实报）。
        browserError = null
        val restoreUrl = pendingRestoreUrl
        pendingRestoreUrl = null
        if (restoreUrl != null) {
            loadActiveTab()
        } else {
            refreshRendererPreview()
        }
    }

    /** 槽最新页面帧 → Bitmap：nativePageFrameSize 取尺寸后直接由 native 拷入像素
     * （jnigraphics），避免 byte[] 中转 + copyPixelsFromBuffer 的两次 8MB 拷贝。 */
    private fun latestPageBitmap(slot: Int): Bitmap? {
        val packed = NativeBridge.nativePageFrameSize(slot)
        if (packed < 0L) return null
        val width = (packed ushr 32).toInt()
        val height = (packed and 0xFFFF_FFFFL).toInt()
        if (width <= 0 || height <= 0 || width > 4_096 || height > 4_096) return null
        val bitmap = Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888)
        return if (NativeBridge.nativeCopyPageFrameToBitmap(slot, bitmap)) bitmap else null
    }

    private fun refreshRendererPreview() {
        pagePreviewOffset = 0f
        // 被逐标签（有快照但无槽）没有本标签帧：预览留空，不可错拿其他槽的帧
        val snapshot = browserState
        val slot = if (snapshot == null) 0 else snapshot.activeRendererSlot
        if (snapshot != null && slot == null) {
            rendererPreview = null
            stopFramePolling()
            return
        }
        val targetSlot = slot ?: 0
        // 帧到达事件驱动（根治固定延迟拉帧窗口竞态）：轮询槽帧版本号（300ms，
        // 仅读原子计数），版本变化才拉像素上屏——LRU 恢复慢于任何窗口时帧一到
        // 即更新（2026-12-26 帧陈旧根治）。
        if (framePollSlot != targetSlot) {
            stopFramePolling()
            framePollSlot = targetSlot
            framePollVersion = -1
            framePollJob = lifecycleScope.launch {
                while (isActive) {
                    val version = NativeBridge.nativePageFrameVersion(targetSlot)
                    if (version >= 0 && version != framePollVersion) {
                        framePollVersion = version
                        val frame = latestPageBitmap(targetSlot)
                        if (frame != null) {
                            pageLoading = false
                            rendererPreview = frame
                            android.util.Log.i(
                                "ZeroWebRole",
                                "renderer page frame ready (slot=$targetSlot v$version)",
                            )
                            // 无新帧（如 attachment 下载接管后停留原页）时快照仍刷新，驱动下载通知
                            refreshBrowserSnapshot()
                        }
                    }
                    delay(300)
                }
            }
        }
    }

    private fun stopFramePolling() {
        framePollJob?.cancel()
        framePollJob = null
        framePollSlot = -1
        framePollVersion = -1
    }

    /** 滚动专用单线程 executor：nativeScroll 是同步 IPC+合成器重光栅（重页一次可达
     * 数百 ms），在 UI 线程直调会卡输入乃至 ANR（2026-12-27 真机 ANR 实证）。单线程
     * 串行化保证增量按序下发；帧解码后回主线程提交 Compose 状态。 */
    private val scrollExecutor = java.util.concurrent.Executors.newSingleThreadExecutor()

    /** 滚动合并：executor 忙时只累计最新待滚量，中间增量作废（滚动语义只关心终态）。
     * 每时刻至多一个在途 IPC 往返——真机全视口重光栅 ~100-300ms/次，逐增量排队会
     * 积压数秒（2026-12-27 真机实报：连续手势后滚动彻底冻结，上下均死）。 */
    private val scrollPendingDelta = java.util.concurrent.atomic.AtomicReference<Float?>(null)
    private val scrollInFlight = java.util.concurrent.atomic.AtomicBoolean(false)

    private fun scrollPage(deltaY: Float) {
        val slot = browserState?.activeRendererSlot ?: return
        if (deltaY != 0f) pagePreviewOffset += deltaY
        scrollPendingDelta.updateAndGet { cur -> (cur ?: 0f) + deltaY }
        if (!scrollInFlight.compareAndSet(false, true)) return
        scrollExecutor.execute {
            try {
                while (true) {
                    val delta = scrollPendingDelta.getAndSet(null) ?: break
                    if (!NativeBridge.nativeScroll(delta)) {
                        runOnUiThread { pagePreviewOffset = 0f }
                        break
                    }
                    val frame = latestPageBitmap(slot)
                    runOnUiThread {
                        // 下拉刷新门控（pageScrollY ≤ 0）依赖此镜像；快速 JNI 读，不阻塞。
                        syncPageScrollY()
                        if (frame != null) {
                            // 新帧已含本次下发滚动量：扣掉对应的预览偏移，帧内容与本地
                            // 平移无缝衔接；未下发增量仍保留在偏移里继续跟手。
                            val rest = pagePreviewOffset - delta
                            pagePreviewOffset = if (kotlin.math.abs(rest) < 0.01f) 0f else rest
                            rendererPreview = frame
                        } else {
                            pagePreviewOffset = 0f
                        }
                    }
                }
            } finally {
                scrollInFlight.set(false)
            }
            // 排空期间新到的增量再排一轮
            if (scrollPendingDelta.get() != null) scrollPage(0f)
        }
    }


    /** 预览点击 → 活动标签渲染槽的 DOM click（坐标按预览显示区归一化）。 */
    private fun pageTap(normX: Float, normY: Float) {
        if (NativeBridge.nativePageTap(normX, normY)) refreshRendererPreview()
    }

    /** 键盘开关：开启时焦点交给页面 IME 托管视图并弹出软键盘，输入经 nativePageText/Key 落页。 */
    private fun toggleKeyboard() {
        val inputView = pageInputView
        val imm = getSystemService(Context.INPUT_METHOD_SERVICE) as? InputMethodManager
        if (inputView == null || imm == null) return
        if (keyboardRequested) {
            keyboardRequested = false
            inputView.imeRequested = false
            imm.hideSoftInputFromWindow(inputView.windowToken, 0)
            inputView.clearFocus()
        } else {
            keyboardRequested = true
            inputView.imeRequested = true
            inputView.requestFocus()
            imm.showSoftInput(inputView, InputMethodManager.SHOW_IMPLICIT)
        }
    }

    private fun registerPageInputView(view: PageInputView) {
        pageInputView = view
        view.onInputCommitted = ::refreshRendererPreview
    }

    /** 下载通知渠道（API 26+，minSdk 26 覆盖）；幂等，重复创建为 no-op。 */
    private fun createDownloadNotificationChannel() {
        val manager = getSystemService(Context.NOTIFICATION_SERVICE) as? NotificationManager ?: return
        manager.createNotificationChannel(
            NotificationChannel(
                DOWNLOAD_NOTIFICATION_CHANNEL,
                getString(R.string.notification_channel_downloads),
                NotificationManager.IMPORTANCE_DEFAULT,
            ),
        )
    }

    /** 快照驱动下载通知（FR-006）：水位线去重，仅 Completed 的新条目通知。 */
    private fun notifyNewDownloads(snapshot: BrowserSnapshot) {
        val latest = snapshot.downloads.maxOfOrNull { it.id } ?: return
        if (notifiedDownloadId == 0L) {
            notifiedDownloadId = latest
            return
        }
        snapshot.downloads
            .filter { it.id > notifiedDownloadId && it.state == "Completed" }
            .maxByOrNull { it.id }
            ?.let { postDownloadNotification(it.filename) }
        notifiedDownloadId = maxOf(notifiedDownloadId, latest)
    }

    private fun postDownloadNotification(filename: String) {
        val manager = getSystemService(Context.NOTIFICATION_SERVICE) as? NotificationManager ?: return
        if (!manager.areNotificationsEnabled()) return
        val notification = Notification.Builder(this, DOWNLOAD_NOTIFICATION_CHANNEL)
            .setSmallIcon(android.R.drawable.stat_sys_download_done)
            .setContentTitle(getString(R.string.notification_download_complete))
            .setContentText(filename)
            .setContentIntent(
                PendingIntent.getActivity(this, 0, Intent(this, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE),
            )
            .setAutoCancel(true)
            .build()
        manager.notify(DOWNLOAD_NOTIFICATION_TAG, 0, notification)
    }

    /** 下载落盘文件（与 facade::record_download 的存储布局耦合，同进程读取）。 */
    private fun downloadFileFor(entry: BrowserDownload): File =
        File(filesDir, "profile/downloads/${entry.id}-${entry.filename}")

    /** SAF 导出（FR-006）：弹出系统文件选择器，用户授予的 URI 由 browser 进程写入。 */
    private fun startExportDownload(entry: BrowserDownload) {
        pendingExportDownload = entry
        exportLauncher.launch(entry.filename)
    }

    private fun exportDownloadTo(entry: BrowserDownload, uri: android.net.Uri) {
        Thread {
            runCatching {
                val bytes = downloadFileFor(entry).readBytes()
                contentResolver.openOutputStream(uri)?.use { stream -> stream.write(bytes) }
                    ?: error("output stream unavailable for $uri")
            }.onFailure { error ->
                android.util.Log.e("ZeroWebRole", "download export failed: $error")
                browserError = getString(R.string.error_download_export_failed)
            }
        }.start()
    }

    /** ACTION_VIEW 打开（FR-006）：FileProvider content URI 只读授予外部查看器。 */
    private fun openDownload(entry: BrowserDownload) {
        val file = downloadFileFor(entry)
        if (!file.isFile) {
            browserError = getString(R.string.error_download_missing)
            return
        }
        val uri = FileProvider.getUriForFile(this, "$packageName.fileprovider", file)
        val intent = Intent(Intent.ACTION_VIEW).setDataAndType(uri, mimeFor(entry.filename))
            .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        runCatching { startActivity(intent) }
            .onFailure { browserError = getString(R.string.error_download_missing) }
    }
}

/**
 * 页面文本输入托管视图（RFC §IF-003 InputConnection 的最小实现）：开启键盘后接管
 * 软键盘连接，commitText → ImeEvent::Commit（CJK 主通路）、删除/回车 → 特殊键
 * keydown+keyup，全部落到活动标签渲染槽的焦点元素。
 */
internal class PageInputView(context: Context) : View(context) {
    /** 键盘开关状态：关闭时 onCreateInputConnection 返回 null（IME 不弹）。 */
    var imeRequested = false

    /** 输入落地后的刷新回调（注入 Activity 的预览刷新）。 */
    var onInputCommitted: (() -> Unit)? = null

    init {
        isFocusable = true
        isFocusableInTouchMode = true
    }

    override fun onCreateInputConnection(outAttrs: EditorInfo): InputConnection? {
        if (!imeRequested) return null
        outAttrs.inputType = InputType.TYPE_CLASS_TEXT
        outAttrs.imeOptions = EditorInfo.IME_FLAG_NO_EXTRACT_UI
        return object : BaseInputConnection(this, false) {
            override fun commitText(text: CharSequence?, newCursorPosition: Int): Boolean {
                val committed = text != null && NativeBridge.nativePageText(text.toString())
                if (committed) onInputCommitted?.invoke()
                return committed
            }

            override fun deleteSurroundingText(beforeLength: Int, afterLength: Int): Boolean {
                val deleted = NativeBridge.nativePageKey("Backspace")
                if (deleted) onInputCommitted?.invoke()
                return deleted
            }

            override fun performEditorAction(actionCode: Int): Boolean {
                val done = NativeBridge.nativePageKey("Enter")
                if (done) onInputCommitted?.invoke()
                return done
            }
        }
    }
}

private fun ByteArray.toBitmap(width: Int, height: Int): Bitmap? {
    if (size != width * height * 4) return null
    return Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888).also { bitmap ->
        bitmap.copyPixelsFromBuffer(ByteBuffer.wrap(this))
    }
}
