package com.leizm.zeroweb.ui.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.leizm.zeroweb.BrowserDownload
import com.leizm.zeroweb.BrowserEntry
import com.leizm.zeroweb.BrowserSnapshot
import com.leizm.zeroweb.R
import com.leizm.zeroweb.ui.components.ErrorBanner

/** 资料页分区：书签 / 历史 / 下载（沿用既有快照数据源）。 */
enum class LibrarySection { BOOKMARKS, HISTORY, DOWNLOADS }

/**
 * 资料页（书签/历史/下载，设计稿 Quiet 列表行样式）：页头（返回 + 标题 + 动作）+
 * 48dp 起行高、发丝线分隔、主文字 + 次要文字、空态文案。
 */
@Composable
fun LibraryPage(
    section: LibrarySection,
    snapshot: BrowserSnapshot,
    error: String?,
    onBack: () -> Unit,
    onOpenUrl: (String) -> Unit,
    onRemoveBookmark: (String) -> Unit,
    onClearHistory: () -> Unit,
    onExportDownload: (BrowserDownload) -> Unit,
    onOpenDownload: (BrowserDownload) -> Unit,
) {
    Column(
        modifier = Modifier
            .fillMaxSize()
            .background(MaterialTheme.colorScheme.background)
            .statusBarsPadding(),
    ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .heightIn(min = 48.dp) // 页头行命中 ≥48dp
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
                text = stringResource(titleRes(section)),
                fontSize = 15.sp,
                fontWeight = FontWeight.SemiBold,
                color = MaterialTheme.colorScheme.onSurface,
                modifier = Modifier
                    .weight(1f)
                    .padding(horizontal = 10.dp),
            )
            if (section == LibrarySection.HISTORY) {
                TextButton(onClick = onClearHistory) {
                    Text(stringResource(R.string.action_clear_all))
                }
            }
        }
        HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant)
        ErrorBanner(error)
        when (section) {
            LibrarySection.BOOKMARKS -> {
                if (snapshot.bookmarks.isEmpty()) {
                    EmptyListText(stringResource(R.string.empty_bookmarks))
                } else {
                    LazyColumn {
                        items(count = snapshot.bookmarks.size, key = { snapshot.bookmarks[it].url }) { index ->
                            EntryRow(
                                entry = snapshot.bookmarks[index],
                                onOpen = { onOpenUrl(snapshot.bookmarks[index].url) },
                                trailing = {
                                    TextButton(onClick = { onRemoveBookmark(snapshot.bookmarks[index].url) }) {
                                        Text(stringResource(R.string.action_delete))
                                    }
                                },
                            )
                        }
                    }
                }
            }
            LibrarySection.HISTORY -> {
                if (snapshot.history.isEmpty()) {
                    EmptyListText(stringResource(R.string.empty_history))
                } else {
                    LazyColumn {
                        items(count = snapshot.history.size, key = { snapshot.history[it].url }) { index ->
                            EntryRow(
                                entry = snapshot.history[index],
                                onOpen = { onOpenUrl(snapshot.history[index].url) },
                                trailing = null,
                            )
                        }
                    }
                }
            }
            LibrarySection.DOWNLOADS -> {
                if (snapshot.downloads.isEmpty()) {
                    EmptyListText(stringResource(R.string.empty_downloads))
                } else {
                    LazyColumn {
                        items(count = snapshot.downloads.size, key = { snapshot.downloads[it].id }) { index ->
                            DownloadRow(
                                entry = snapshot.downloads[index],
                                onExport = { onExportDownload(snapshot.downloads[index]) },
                                onOpen = { onOpenDownload(snapshot.downloads[index]) },
                            )
                        }
                    }
                }
            }
        }
    }
}

private fun titleRes(section: LibrarySection): Int = when (section) {
    LibrarySection.BOOKMARKS -> R.string.page_bookmarks
    LibrarySection.HISTORY -> R.string.page_history
    LibrarySection.DOWNLOADS -> R.string.page_downloads
}

@Composable
private fun EmptyListText(text: String) {
    Text(
        text = text,
        fontSize = 14.sp,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        modifier = Modifier
            .fillMaxWidth()
            .padding(16.dp),
    )
}

/** 列表行：行高 ≥48dp，主文字 + 次要文字，发丝线分隔；可选尾随动作。 */
@Composable
private fun EntryRow(
    entry: BrowserEntry,
    onOpen: () -> Unit,
    trailing: (@Composable () -> Unit)?,
) {
    Column {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .heightIn(min = 48.dp)
                .clickable(onClick = onOpen)
                .padding(horizontal = 16.dp, vertical = 12.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Column(modifier = Modifier.weight(1f)) {
                Text(
                    text = entry.displayTitle,
                    fontSize = 14.sp,
                    color = MaterialTheme.colorScheme.onSurface,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                Text(
                    text = entry.url,
                    fontSize = 12.sp,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            trailing?.invoke()
        }
        HorizontalDivider(
            modifier = Modifier.padding(horizontal = 16.dp),
            color = MaterialTheme.colorScheme.outlineVariant,
        )
    }
}

/** 下载行：文件名 + 来源/状态；Completed 附导出/打开动作（FR-006 沿用既有逻辑）。 */
@Composable
private fun DownloadRow(
    entry: BrowserDownload,
    onExport: () -> Unit,
    onOpen: () -> Unit,
) {
    Column {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .heightIn(min = 48.dp)
                .padding(horizontal = 16.dp, vertical = 12.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Column(modifier = Modifier.weight(1f)) {
                Text(
                    text = entry.filename,
                    fontSize = 14.sp,
                    color = MaterialTheme.colorScheme.onSurface,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                Text(
                    text = entry.url,
                    fontSize = 12.sp,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                Text(
                    text = entry.state,
                    fontSize = 11.sp,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
            if (entry.state == "Completed") {
                TextButton(onClick = onExport) {
                    Text(stringResource(R.string.action_export))
                }
                TextButton(onClick = onOpen) {
                    Text(stringResource(R.string.action_open))
                }
            }
        }
        HorizontalDivider(
            modifier = Modifier.padding(horizontal = 16.dp),
            color = MaterialTheme.colorScheme.outlineVariant,
        )
    }
}
