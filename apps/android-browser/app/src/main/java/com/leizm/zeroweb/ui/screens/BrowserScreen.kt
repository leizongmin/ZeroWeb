package com.leizm.zeroweb.ui.screens

import android.graphics.Bitmap
import androidx.activity.compose.BackHandler
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.exponentialDecay
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.detectVerticalDragGestures
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch
import com.leizm.zeroweb.NativeBridge
import org.json.JSONObject
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import com.leizm.zeroweb.BrowserDownload
import com.leizm.zeroweb.BrowserSnapshot
import com.leizm.zeroweb.PageInputView
import com.leizm.zeroweb.R
import com.leizm.zeroweb.ui.components.AddressPill
import com.leizm.zeroweb.ui.components.ErrorBanner
import com.leizm.zeroweb.ui.components.MenuSheetContent
import com.leizm.zeroweb.ui.components.QuietBottomBar
import com.leizm.zeroweb.ui.components.UrlInputOverlay

/** 顶层页面状态（FR-007 返回层次：临时层 → 概览/资料/设置页 → 页面后退 → 退出）。 */
enum class BrowserPage { BROWSE, OVERVIEW, BOOKMARKS, HISTORY, DOWNLOADS, SETTINGS }

/**
 * 浏览器主屏（RFC IF-001 方向 A）：浏览页（顶地址药丸 + 内容视口 + 底部条）、标签概览
 * （内联搜索 + 关闭撤销）、书签/历史/下载三页、设置页，以及 UrlInputOverlay / MenuSheet
 * 两层临时界面。系统返回由单个 BackHandler 按「地址输入 > 概览/资料/设置页」优先级处理
 * （概览搜索框在其屏内 handler 先收起）；MenuSheet 为独立弹窗窗口，自身消费返回键。
 */
@OptIn(ExperimentalMaterial3Api::class) // ModalBottomSheet 在当前 material3 标记实验性，签名自 1.0 起稳定
@Composable
internal fun BrowserScreen(
    snapshot: BrowserSnapshot,
    error: String?,
    readyServiceCount: Int,
    nativeVersion: String,
    isLoading: Boolean,
    rendererPreview: Bitmap?,
    keyboardRequested: Boolean,
    tabThumbnails: Map<Long, ImageBitmap>,
    onNavigate: (String) -> Unit,
    onGoBack: () -> Unit,
    /** 底栏主页键：导航到设置的主页 URL（Chrome home 键语义）。 */
    onHome: () -> Unit,
    onGoForward: () -> Unit,
    onReload: () -> Unit,
    onNewTab: () -> Unit,
    /** 活动标签滚动偏移（≤0 = 页首）：下拉刷新手势门控（项 3）。 */
    pageScrollY: Float,
    /** 已下发给合成器、尚未反映在当前预览帧的滚动量（设备 px）：用于即时视觉平移。 */
    pagePreviewOffset: Float,
    onRestoreClosedTab: (String) -> Unit,
    onSelectTab: (Long) -> Unit,
    onCloseTab: (Long) -> Unit,
    onToggleBookmark: () -> Unit,
    onRemoveBookmark: (String) -> Unit,
    onClearHistory: () -> Unit,
    onPageScroll: (Float) -> Unit,
    onPageTap: (Float, Float) -> Unit,
    onPageViewportSizeChanged: (Int, Int) -> Unit,
    onToggleKeyboard: () -> Unit,
    onPageInputViewCreated: (PageInputView) -> Unit,
    onExportDownload: (BrowserDownload) -> Unit,
    onOpenDownload: (BrowserDownload) -> Unit,
) {
    var page by remember { mutableStateOf(BrowserPage.BROWSE) }
    var showMenu by remember { mutableStateOf(false) }
    var showUrlInput by remember { mutableStateOf(false) }
    // FR-007：地址输入覆盖层（第一层）优先于概览/资料页（第二层）；浏览页无层时交还
    // Activity 级回调（页面后退 → 退出）
    BackHandler(enabled = showUrlInput || page != BrowserPage.BROWSE) {
        when {
            showUrlInput -> showUrlInput = false
            else -> page = BrowserPage.BROWSE
        }
    }
    // URL 驱动设置页：地址栏/历史列表的 zero://settings 导航切到 Compose 设置页
    //（welcome 占位页面在上层被设置页覆盖；返回键回浏览页，FR-007 页级层）
    val activeTab = snapshot.tabs.firstOrNull { it.id == snapshot.activeTabId }
    LaunchedEffect(activeTab?.url) {
        android.util.Log.d("ZW-PAGE", "url effect: ${activeTab?.url}")
        if (activeTab?.url == "zero://settings") {
            android.util.Log.d("ZW-PAGE", "switching page -> SETTINGS")
            page = BrowserPage.SETTINGS
        }
    }
    Box(
        modifier = Modifier
            .fillMaxSize()
            .background(MaterialTheme.colorScheme.background)
            .testTag("zeroWebBrowser"),
    ) {
        when (page) {
            BrowserPage.BROWSE -> BrowsePane(
                snapshot = snapshot,
                error = error,
                isLoading = isLoading,
                rendererPreview = rendererPreview,
                tabThumbnails = tabThumbnails,
                activeTabUrl = activeTab?.url,
                pageScrollY = pageScrollY,
                pagePreviewOffset = pagePreviewOffset,
                onOpenUrlInput = { showUrlInput = true },
                onOpenMenu = { showMenu = true },
                onOpenOverview = { page = BrowserPage.OVERVIEW },
                onNewTab = onNewTab,
                onToggleBookmark = onToggleBookmark,
                onReloadPage = onReload,
                onGoBack = onGoBack,
                onHome = onHome,
                onPageScroll = onPageScroll,
                onPageTap = onPageTap,
                onPageViewportSizeChanged = onPageViewportSizeChanged,
                onPageInputViewCreated = onPageInputViewCreated,
            )
            BrowserPage.OVERVIEW -> TabOverviewScreen(
                snapshot = snapshot,
                tabThumbnails = tabThumbnails,
                error = error,
                onBack = { page = BrowserPage.BROWSE },
                onSelectTab = { id ->
                    onSelectTab(id)
                    page = BrowserPage.BROWSE
                },
                onCloseTab = onCloseTab,
                onNewTab = {
                    onNewTab()
                    page = BrowserPage.BROWSE
                },
                onHome = {
                    // 设置页主页网址（settings.json home_url）优先；未配置回落
                    // 新建标签（zero://newtab，与旧行为一致）
                    val homeUrl = runCatching {
                        org.json.JSONObject(NativeBridge.nativeGetSettingsJson())
                            .optString("homeUrl", "")
                    }.getOrDefault("")
                    if (homeUrl.isNotEmpty()) onNavigate(homeUrl) else onNewTab()
                    page = BrowserPage.BROWSE
                },
                onOpenMenu = { showMenu = true },
                onRestoreClosedTab = { url ->
                    onRestoreClosedTab(url)
                    page = BrowserPage.BROWSE
                },
            )
            BrowserPage.SETTINGS -> SettingsScreen(
                nativeVersion = nativeVersion,
                readyServiceCount = readyServiceCount,
                error = error,
                onBack = { page = BrowserPage.BROWSE },
            )
            BrowserPage.BOOKMARKS -> LibraryPage(
                section = LibrarySection.BOOKMARKS,
                snapshot = snapshot,
                error = error,
                onBack = { page = BrowserPage.BROWSE },
                onOpenUrl = onNavigate,
                onRemoveBookmark = onRemoveBookmark,
                onClearHistory = onClearHistory,
                onExportDownload = onExportDownload,
                onOpenDownload = onOpenDownload,
            )
            BrowserPage.HISTORY -> LibraryPage(
                section = LibrarySection.HISTORY,
                snapshot = snapshot,
                error = error,
                onBack = { page = BrowserPage.BROWSE },
                onOpenUrl = onNavigate,
                onRemoveBookmark = onRemoveBookmark,
                onClearHistory = onClearHistory,
                onExportDownload = onExportDownload,
                onOpenDownload = onOpenDownload,
            )
            BrowserPage.DOWNLOADS -> LibraryPage(
                section = LibrarySection.DOWNLOADS,
                snapshot = snapshot,
                error = error,
                onBack = { page = BrowserPage.BROWSE },
                onOpenUrl = onNavigate,
                onRemoveBookmark = onRemoveBookmark,
                onClearHistory = onClearHistory,
                onExportDownload = onExportDownload,
                onOpenDownload = onOpenDownload,
            )
        }
        if (showUrlInput) {
            // 全屏覆盖层盖住所有页面内容（FR-007 第一层）
            UrlInputOverlay(
                pageTitle = activeTab?.title.orEmpty(),
                pageUrl = activeTab?.url.orEmpty(),
                history = snapshot.history,
                bookmarks = snapshot.bookmarks,
                onDismiss = { showUrlInput = false },
                onSubmit = { url ->
                    showUrlInput = false
                    onNavigate(url)
                },
            )
        }
    }
    if (showMenu) {
        val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)
        ModalBottomSheet(
            onDismissRequest = { showMenu = false },
            sheetState = sheetState,
            shape = RoundedCornerShape(topStart = 16.dp, topEnd = 16.dp),
            containerColor = MaterialTheme.colorScheme.surfaceContainerHighest,
        ) {
            MenuSheetContent(
                readyServiceCount = readyServiceCount,
                nativeVersion = nativeVersion,
                keyboardRequested = keyboardRequested,
                canGoForward = snapshot.canGoForward,
                onGoForward = {
                    showMenu = false
                    onGoForward()
                },
                onNewTab = {
                    showMenu = false
                    onNewTab()
                    page = BrowserPage.BROWSE
                },
                onOpenBookmarks = {
                    showMenu = false
                    page = BrowserPage.BOOKMARKS
                },
                onOpenHistory = {
                    showMenu = false
                    page = BrowserPage.HISTORY
                },
                onOpenDownloads = {
                    showMenu = false
                    page = BrowserPage.DOWNLOADS
                },
                onToggleKeyboard = {
                    showMenu = false
                    onToggleKeyboard()
                },
                onOpenSettings = {
                    showMenu = false
                    page = BrowserPage.SETTINGS
                },
            )
        }
    }
}

/** 浏览页（设计稿方向 A）：顶部地址药丸 + 内容视口（圆角浮起）+ 56dp 底部条。 */
@Composable
private fun BrowsePane(
    snapshot: BrowserSnapshot,
    error: String?,
    isLoading: Boolean,
    rendererPreview: Bitmap?,
    tabThumbnails: Map<Long, ImageBitmap>,
    activeTabUrl: String?,
    onOpenUrlInput: () -> Unit,
    onOpenMenu: () -> Unit,
    onOpenOverview: () -> Unit,
    onNewTab: () -> Unit,
    onToggleBookmark: () -> Unit,
    onReloadPage: () -> Unit,
    onGoBack: () -> Unit,
    /** 底栏主页键：导航到设置的主页 URL。 */
    onHome: () -> Unit,
    pageScrollY: Float,
    pagePreviewOffset: Float,
    onPageScroll: (Float) -> Unit,
    onPageTap: (Float, Float) -> Unit,
    onPageViewportSizeChanged: (Int, Int) -> Unit,
    onPageInputViewCreated: (PageInputView) -> Unit,
) {
    Column(
        modifier = Modifier
            .fillMaxSize()
            .background(MaterialTheme.colorScheme.background)
            .statusBarsPadding(),
    ) {
        AddressPill(
            url = activeTabUrl,
            bookmarked = snapshot.bookmarked,
            isLoading = isLoading,
            onOpenInput = onOpenUrlInput,
            onRefresh = onReloadPage,
            onToggleBookmark = onToggleBookmark,
            modifier = Modifier.padding(start = 10.dp, end = 10.dp, top = 8.dp, bottom = 6.dp),
        )
        // 导航加载反馈（Chrome 式顶部通栏进度条）：导航派发到页面帧就绪期间显示
        if (isLoading) {
            androidx.compose.material3.LinearProgressIndicator(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 10.dp),
                color = MaterialTheme.colorScheme.primary,
                trackColor = MaterialTheme.colorScheme.surfaceContainerHighest,
            )
        }
        ErrorBanner(error)
        // 内容视口：设计稿 2dp 顶距 / 8dp 侧距 / 顶部 14dp 圆角浮起
        Box(
            modifier = Modifier
                .weight(1f)
                .fillMaxWidth()
                .padding(top = 2.dp)
                .padding(horizontal = 8.dp)
                .clip(RoundedCornerShape(topStart = 14.dp, topEnd = 14.dp))
                .background(MaterialTheme.colorScheme.surfaceContainerHighest)
                // 视口取内容区实测尺寸（不含 padding，不被帧位图宽高比反推）；
                // 挂在 Image 上会拿到位图按比例撑出的高度，底部仍被底栏裁掉。
                .onSizeChanged { onPageViewportSizeChanged(it.width, it.height) },
        ) {
            // 下拉刷新手势门控（项 3）：仅页首（scrollY ≤ 0）包裹 PullToRefreshBox
            // 启用下拉刷新；页中滚动状态改用普通 Box（帧上的垂直拖拽手势已消费滚动，
            // 双手势竞争时以滚动优先）。刷新走恢复装载口 nativeLoadActiveTab（重发
            // 当前 URL，不推重复历史条目——桌面 refresh 同语义）。
            val frame: @Composable () -> Unit = {
                val canPull = pageScrollY <= 0f
                val scrollYState = rememberUpdatedState(pageScrollY)
                val currentReload = rememberUpdatedState(onReloadPage)
                val currentScroll = rememberUpdatedState(onPageScroll)
                val inputScope = rememberCoroutineScope()
                var flingJob by remember { mutableStateOf<Job?>(null) }
                rendererPreview?.let { preview ->
                    var totalDragY = 0f
                    var velocityY = 0f
                    var lastSampleMs = 0L
                    var previewSize by remember { mutableStateOf(IntSize.Zero) }
                    Image(
                        bitmap = preview.asImageBitmap(),
                        contentDescription = stringResource(R.string.preview_page_frame_content),
                        contentScale = ContentScale.FillWidth,
                        // 刀㊼（2026-12-27）：帧按整屏视口渲染（393×914 CSS），比内容 Box
                        //（地址栏+底栏占用后 ~780 CSS）高——默认 Center 对齐会把页首裁掉
                        // ~70px（scroll-test 首屏 S1-TOP 半截实证）。TopStart 对齐 = 页首
                        // 永可见，超出部分只在下方（视口正确尺寸注入见后续切片）。
                        alignment = Alignment.TopStart,
                        modifier = Modifier
                            .fillMaxWidth()
                            // 本地预览平移：合成器新帧到达前按已下发滚动量平移当前位图，
                            // 手势/惯性即时跟手（新帧到达时 offset 扣减，视觉无跳变）。
                            .graphicsLayer { translationY = -pagePreviewOffset }
                            .onSizeChanged { previewSize = it }
                            .pointerInput(canPull) {
                                detectVerticalDragGestures(
                                    onDragStart = {
                                        flingJob?.cancel()
                                        flingJob = null
                                        totalDragY = 0f
                                        velocityY = 0f
                                        lastSampleMs = 0L
                                    },
                                    onVerticalDrag = { change, amount ->
                                        // 连续滚动：每笔拖拽增量实时下发（不再累积到松手才滚）。
                                        // 速度采样用于松手后的惯性衰减。
                                        val now = change.uptimeMillis
                                        if (lastSampleMs > 0L) {
                                            val dt = (now - lastSampleMs).coerceAtLeast(1L)
                                            val instant = amount / (dt / 1000f)
                                            velocityY = velocityY * 0.75f + instant * 0.25f
                                        }
                                        lastSampleMs = now
                                        val atTop = scrollYState.value <= 0f
                                        if (atTop && amount > 0f) {
                                            // 页首下拉：累积刷新手势（松手超阈值触发 reload），不滚页。
                                            totalDragY += amount
                                        } else {
                                            totalDragY = 0f
                                            currentScroll.value(-amount)
                                        }
                                    },
                                    onDragEnd = {
                                        val atTop = scrollYState.value <= 0f
                                        if (atTop && totalDragY > 240f) {
                                            android.util.Log.i("ZeroWebRole", "pull-refresh gesture: dragY=$totalDragY")
                                            currentReload.value()
                                        } else if (kotlin.math.abs(velocityY) > 120f) {
                                            // 松手惯性：exponentialDecay 逐帧下发滚动增量（桌面滚动平滑感）。
                                            val startVelocity = -velocityY
                                            flingJob = inputScope.launch {
                                                val fling = Animatable(0f)
                                                var previous = 0f
                                                fling.animateDecay(
                                                    initialVelocity = startVelocity,
                                                    animationSpec = exponentialDecay(frictionMultiplier = 1.2f),
                                                ) {
                                                    val delta = value - previous
                                                    previous = value
                                                    currentScroll.value(delta)
                                                }
                                            }
                                        }
                                        totalDragY = 0f
                                        velocityY = 0f
                                        lastSampleMs = 0L
                                    },
                                    onDragCancel = {
                                        totalDragY = 0f
                                        velocityY = 0f
                                        lastSampleMs = 0L
                                    },
                                )
                            }
                            .pointerInput(Unit) {
                                // 左缘侧滑返回手势（对齐系统手势导航）：起点在左缘
                                // 40px 内、水平拖过 120px 松手即返回（不做跟手动画的
                                // 简化版；纯水平滑出阈值，斜滑仍由垂直滚动消费）。
                                var startX = 0f
                                var totalX = 0f
                                detectHorizontalDragGestures(
                                    onDragStart = { offset ->
                                        startX = offset.x
                                        totalX = 0f
                                    },
                                    onHorizontalDrag = { change, amount ->
                                        totalX += amount
                                        change.consume()
                                    },
                                    onDragEnd = {
                                        if (startX < 40f && totalX > 120f) onGoBack()
                                    },
                                )
                            }
                            .pointerInput(Unit) {
                                // 点击坐标按显示区归一化，native 侧映射回页面视口（RFC M3 触摸）。
                                // 刀㊼：帧位图按整屏视口渲染（比 bounds 高，TopStart 顶对齐显示，
                                // 底部溢出裁剪）——norm 必须对「实际显示矩形」取比（FillWidth
                                // 缩放后的位图高），按 bounds 高归一会把落点系统性压低
                                // （914/818 ≈ 12% 屏高），滚动页面/视口下部点击全 miss。
                                detectTapGestures { offset ->
                                    if (previewSize.width > 0 && previewSize.height > 0) {
                                        val bmpW = preview.width.coerceAtLeast(1)
                                        val bmpH = preview.height.coerceAtLeast(1)
                                        val fillScale = previewSize.width / bmpW.toFloat()
                                        val displayedHeight = bmpH * fillScale
                                        onPageTap(
                                            offset.x / previewSize.width,
                                            (offset.y / displayedHeight).coerceIn(0f, 1f),
                                        )
                                    }
                                }
                            }
                            .testTag("rendererPreview"),
                    )
                    // 页面 IME 托管视图：1dp 隐形槽承载软键盘连接，输入经 native 落到焦点元素
                    AndroidView(
                        factory = { context -> PageInputView(context).also(onPageInputViewCreated) },
                        modifier = Modifier
                            .fillMaxWidth()
                            .height(1.dp),
                    )
                }
            }
            if (pageScrollY <= 0f) {
                PullToRefreshBox(
                    isRefreshing = isLoading,
                    onRefresh = onReloadPage,
                    modifier = Modifier.fillMaxSize(),
                    // 页帧位图按宽铺满、顶部对齐：帧尺寸 = 视口 CSS×密度（宽高比与
                    // 页面一致），顶部对齐保证页首（问候/搜索框）不被居中裁掉。
                    contentAlignment = Alignment.TopCenter,
                ) {
                    frame()
                }
            } else {
                Box(
                    modifier = Modifier.fillMaxSize(),
                    contentAlignment = Alignment.TopCenter,
                ) {
                    frame()
                }
            }
        }
        QuietBottomBar(
            tabCount = snapshot.tabs.size,
            onHome = onHome,
            onNewTab = onNewTab,
            onOpenTabs = onOpenOverview,
            onOpenMenu = onOpenMenu,
        )
    }
}
