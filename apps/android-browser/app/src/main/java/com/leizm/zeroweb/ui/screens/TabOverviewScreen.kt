package com.leizm.zeroweb.ui.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.FloatingActionButton
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.leizm.zeroweb.BrowserSnapshot
import com.leizm.zeroweb.R
import com.leizm.zeroweb.ui.components.ErrorBanner
import com.leizm.zeroweb.ui.components.QuietBottomBar
import com.leizm.zeroweb.ui.components.TabCard
import kotlinx.coroutines.launch

/**
 * 标签概览（设计稿 ov-*）：顶部返回 + 「标签页 · N」 + 搜索（预留禁用），双列卡片网格 +
 * 右下 FAB 新建 + 底部条沿用。系统返回回浏览页（FR-007，由 BrowserScreen 统一处理）。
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
) {
    val snackbarHostState = remember { SnackbarHostState() }
    val scope = rememberCoroutineScope()
    val untitledTitle = stringResource(R.string.tab_untitled)
    val closedMessage = stringResource(R.string.tab_closed_snackbar)
    Column(
        modifier = Modifier
            .fillMaxSize()
            .background(MaterialTheme.colorScheme.background)
            .statusBarsPadding(),
    ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .height(48.dp) // 设计稿页头 48dp；返回/搜索钮 48×48dp 命中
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
                text = stringResource(R.string.overview_title, snapshot.tabs.size),
                fontSize = 15.sp,
                fontWeight = FontWeight.SemiBold,
                color = MaterialTheme.colorScheme.onSurface,
                modifier = Modifier
                    .weight(1f)
                    .padding(horizontal = 10.dp),
            )
            // 搜索：预留入口（本期无页内搜索），禁用态
            IconButton(onClick = {}, enabled = false, modifier = Modifier.size(48.dp)) {
                Icon(
                    painter = painterResource(R.drawable.ic_search),
                    contentDescription = stringResource(R.string.desc_search),
                    tint = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        }
        ErrorBanner(error)
        Box(modifier = Modifier.weight(1f).fillMaxWidth()) {
            if (snapshot.tabs.isEmpty()) {
                // 空态卡（设计稿 .tcard 版式简化）
                Box(
                    modifier = Modifier
                        .align(Alignment.Center)
                        .padding(24.dp)
                        .background(
                            MaterialTheme.colorScheme.surfaceContainerHighest,
                            RoundedCornerShape(12.dp),
                        )
                        .border(1.dp, MaterialTheme.colorScheme.outlineVariant, RoundedCornerShape(12.dp))
                        .padding(horizontal = 24.dp, vertical = 16.dp),
                ) {
                    Text(
                        text = stringResource(R.string.empty_tabs),
                        fontSize = 14.sp,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
            } else {
                LazyVerticalGrid(
                    columns = GridCells.Fixed(2), // 设计稿双列卡片
                    modifier = Modifier.fillMaxSize(),
                    contentPadding = PaddingValues(10.dp),
                    verticalArrangement = Arrangement.spacedBy(10.dp),
                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    items(
                        count = snapshot.tabs.size,
                        key = { snapshot.tabs[it].id },
                    ) { index ->
                        val tab = snapshot.tabs[index]
                        TabCard(
                            title = tab.displayTitle(untitledTitle),
                            url = tab.url.orEmpty(),
                            thumbnail = tabThumbnails[tab.id],
                            onSelect = { onSelectTab(tab.id) },
                            onClose = {
                                onCloseTab(tab.id)
                                // 撤销 snackbar 简化为提示（FR-003 语义，本期不含撤销动作）
                                scope.launch { snackbarHostState.showSnackbar(closedMessage) }
                            },
                        )
                    }
                }
            }
            // FAB 新建：52dp 圆形（≥48dp 命中），右下悬浮于网格上方
            FloatingActionButton(
                onClick = onNewTab,
                modifier = Modifier
                    .align(Alignment.BottomEnd)
                    .padding(16.dp)
                    .size(52.dp),
                shape = androidx.compose.foundation.shape.CircleShape,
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
            onHome = onHome,
            onOpenTabs = { /* 已在概览页 */ },
            onOpenMenu = onOpenMenu,
        )
    }
}
