package com.leizm.zeroweb.ui.screens

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.material3.FloatingActionButton
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.SnackbarDuration
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.SnackbarResult
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.leizm.zeroweb.BrowserSnapshot
import com.leizm.zeroweb.R
import com.leizm.zeroweb.ui.components.ErrorBanner
import com.leizm.zeroweb.ui.components.QuietBottomBar
import com.leizm.zeroweb.ui.components.TabCard
import kotlinx.coroutines.launch

/** 被关闭标签的恢复记录（撤销关闭用，FR-003）：不恢复历史栈，仅按 URL 新建标签。 */
private data class ClosedTabRecord(val title: String?, val url: String?)

/**
 * 标签概览（设计稿 ov-*）：顶部返回 + 「标签页 · N」 + 搜索（展开内联过滤框，标题/URL
 * 大小写不敏感 contains 过滤），双列卡片网格 + 右下 FAB 新建 + 底部条沿用；关闭标签附
 * 「撤销」snackbar。系统返回：搜索框为页内临时层（先收起），再回浏览页（FR-007）。
 */
@Composable
fun TabOverviewScreen(
    snapshot: BrowserSnapshot,
    tabThumbnails: Map<Long, ImageBitmap>,
    error: String?,
    onBack: () -> Unit,
    onSelectTab: (Long) -> Unit,
    onCloseTab: (Long) -> Unit,
    onNewTab: () -> Unit,
    onHome: () -> Unit,
    onOpenMenu: () -> Unit,
    onRestoreClosedTab: (String) -> Unit,
) {
    val snackbarHostState = remember { SnackbarHostState() }
    val scope = rememberCoroutineScope()
    val untitledTitle = stringResource(R.string.tab_untitled)
    val closedMessage = stringResource(R.string.tab_closed_snackbar)
    val undoLabel = stringResource(R.string.action_undo)
    var searchActive by remember { mutableStateOf(false) }
    var query by remember { mutableStateOf("") }
    var lastClosedTab by remember { mutableStateOf<ClosedTabRecord?>(null) }
    val filteredTabs = remember(snapshot.tabs, query) {
        if (query.isBlank()) {
            snapshot.tabs
        } else {
            snapshot.tabs.filter { tab ->
                tab.title?.contains(query, ignoreCase = true) == true ||
                    tab.url?.contains(query, ignoreCase = true) == true
            }
        }
    }
    val closeSearch = {
        searchActive = false
        query = ""
    }
    // FR-007：搜索框为概览页内临时层，先于页级返回（本 handler 后于 BrowserScreen 的
    // handler 注册，优先级更高）
    BackHandler(enabled = searchActive) { closeSearch() }
    val filterFocus = remember { FocusRequester() }
    LaunchedEffect(searchActive) {
        if (searchActive) filterFocus.requestFocus()
    }
    Column(
        modifier = Modifier
            .fillMaxSize()
            .background(MaterialTheme.colorScheme.background)
            .statusBarsPadding()
            .imePadding(),
    ) {
        if (searchActive) {
            OverviewSearchRow(
                query = query,
                onQueryChange = { query = it },
                focusRequester = filterFocus,
                onClose = closeSearch,
                onClear = { query = "" },
            )
        } else {
            OverviewHeaderRow(
                title = stringResource(R.string.overview_title, snapshot.tabs.size),
                onBack = onBack,
                onOpenSearch = { searchActive = true },
            )
        }
        ErrorBanner(error)
        Box(modifier = Modifier.weight(1f).fillMaxWidth()) {
            when {
                snapshot.tabs.isEmpty() -> Box(
                    modifier = Modifier.fillMaxSize(),
                    contentAlignment = Alignment.Center,
                ) {
                    OverviewEmptyCard(stringResource(R.string.empty_tabs))
                }
                filteredTabs.isEmpty() -> Box(
                    modifier = Modifier.fillMaxSize(),
                    contentAlignment = Alignment.Center,
                ) {
                    OverviewEmptyCard(stringResource(R.string.no_matching_tabs))
                }
                else -> LazyVerticalGrid(
                    columns = GridCells.Fixed(2), // 设计稿双列卡片
                    modifier = Modifier.fillMaxSize(),
                    contentPadding = PaddingValues(10.dp),
                    verticalArrangement = Arrangement.spacedBy(10.dp),
                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    items(
                        count = filteredTabs.size,
                        key = { filteredTabs[it].id },
                    ) { index ->
                        val tab = filteredTabs[index]
                        TabCard(
                            title = tab.displayTitle(untitledTitle),
                            url = tab.url.orEmpty(),
                            thumbnail = tabThumbnails[tab.id],
                            onSelect = { onSelectTab(tab.id) },
                            onClose = {
                                onCloseTab(tab.id)
                                lastClosedTab = ClosedTabRecord(tab.title, tab.url)
                                // 撤销：以原 URL 新建标签恢复（不恢复历史栈，任务口径）；
                                // 新 snackbar 会取代上一条（showSnackbar 互斥）
                                scope.launch {
                                    val result = snackbarHostState.showSnackbar(
                                        message = closedMessage,
                                        actionLabel = undoLabel,
                                        duration = SnackbarDuration.Long,
                                    )
                                    when (result) {
                                        SnackbarResult.ActionPerformed -> {
                                            val record = lastClosedTab
                                            lastClosedTab = null
                                            record?.url?.let(onRestoreClosedTab)
                                        }
                                        SnackbarResult.Dismissed -> lastClosedTab = null
                                    }
                                }
                            },
                        )
                    }
                }
            }
            // FAB 新建：52dp 圆形（≥48dp 命中），右下悬浮于网格上方；新建后撤销记录作废
            FloatingActionButton(
                onClick = {
                    lastClosedTab = null
                    onNewTab()
                },
                modifier = Modifier
                    .align(Alignment.BottomEnd)
                    .padding(16.dp)
                    .size(52.dp),
                shape = CircleShape,
                containerColor = MaterialTheme.colorScheme.primary,
                contentColor = MaterialTheme.colorScheme.onPrimary,
            ) {
                Icon(
                    painter = painterResource(R.drawable.ic_add),
                    contentDescription = stringResource(R.string.action_new_tab),
                )
            }
            SnackbarHost(
                hostState = snackbarHostState,
                modifier = Modifier
                    .align(Alignment.BottomCenter)
                    .padding(bottom = 8.dp),
            )
        }
        QuietBottomBar(
            tabCount = snapshot.tabs.size,
            // 底部条主页：回浏览页（同样作废撤销记录）
            onHome = {
                lastClosedTab = null
                onHome()
            },
            // 新标签（+）：作废撤销记录后新建（与概览页既有 + 按钮同语义）
            onNewTab = {
                lastClosedTab = null
                onNewTab()
            },
            onOpenTabs = { /* 已在概览页 */ },
            onOpenMenu = onOpenMenu,
        )
    }
}

/** 概览页头（设计稿 ov-top，48dp）：返回 + 「标签页 · N」 + 搜索（48×48dp 命中）。 */
@Composable
private fun OverviewHeaderRow(
    title: String,
    onBack: () -> Unit,
    onOpenSearch: () -> Unit,
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .height(48.dp) // 设计稿页头 48dp
            .padding(horizontal = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        IconButton(onClick = onBack, modifier = Modifier.size(48.dp)) {
            Icon(
                painter = painterResource(R.drawable.ic_arrow_back),
                contentDescription = stringResource(R.string.action_back),
                tint = MaterialTheme.colorScheme.onSurface,
            )
        }
        Text(
            text = title,
            fontSize = 15.sp,
            fontWeight = FontWeight.SemiBold,
            color = MaterialTheme.colorScheme.onSurface,
            modifier = Modifier
                .weight(1f)
                .padding(horizontal = 10.dp),
        )
        IconButton(onClick = onOpenSearch, modifier = Modifier.size(48.dp)) {
            Icon(
                painter = painterResource(R.drawable.ic_search),
                contentDescription = stringResource(R.string.desc_search),
                tint = MaterialTheme.colorScheme.onSurface,
            )
        }
    }
}

/** 内联搜索行（覆盖页头）：返回收起 + 过滤药丸（聚焦） + 清除钮；行高 48dp。 */
@Composable
private fun OverviewSearchRow(
    query: String,
    onQueryChange: (String) -> Unit,
    focusRequester: FocusRequester,
    onClose: () -> Unit,
    onClear: () -> Unit,
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .height(48.dp)
            .padding(horizontal = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        IconButton(onClick = onClose, modifier = Modifier.size(48.dp)) {
            Icon(
                painter = painterResource(R.drawable.ic_arrow_back),
                contentDescription = stringResource(R.string.action_back),
                tint = MaterialTheme.colorScheme.onSurface,
            )
        }
        Box(
            modifier = Modifier
                .weight(1f)
                .height(40.dp) // 视觉药丸 40dp，行高 48dp
                .background(
                    MaterialTheme.colorScheme.surfaceContainerHighest,
                    RoundedCornerShape(percent = 50),
                )
                .border(1.dp, MaterialTheme.colorScheme.outlineVariant, RoundedCornerShape(percent = 50))
                .padding(horizontal = 14.dp),
            contentAlignment = Alignment.CenterStart,
        ) {
            if (query.isEmpty()) {
                Text(
                    text = stringResource(R.string.filter_tabs_hint),
                    fontSize = 14.sp,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            BasicTextField(
                value = query,
                onValueChange = onQueryChange,
                modifier = Modifier
                    .fillMaxWidth()
                    .focusRequester(focusRequester)
                    .testTag("tabFilter"),
                textStyle = TextStyle(
                    color = MaterialTheme.colorScheme.onSurface,
                    fontSize = 14.sp,
                ),
                singleLine = true,
            )
        }
        if (query.isNotEmpty()) {
            IconButton(onClick = onClear, modifier = Modifier.size(48.dp)) {
                Icon(
                    painter = painterResource(R.drawable.ic_close),
                    contentDescription = stringResource(R.string.desc_clear_input),
                    tint = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        } else {
            Spacer(Modifier.size(48.dp))
        }
    }
}

/** 空态卡（设计稿 .tcard 版式简化）：无标签页 / 无匹配标签共用。 */
@Composable
private fun OverviewEmptyCard(text: String) {
    Box(
        modifier = Modifier
            .padding(24.dp)
            .background(
                MaterialTheme.colorScheme.surfaceContainerHighest,
                RoundedCornerShape(12.dp),
            )
            .border(1.dp, MaterialTheme.colorScheme.outlineVariant, RoundedCornerShape(12.dp))
            .padding(horizontal = 24.dp, vertical = 16.dp),
    ) {
        Text(
            text = text,
            fontSize = 14.sp,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
}
