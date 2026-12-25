package com.leizm.zeroweb.ui.components

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.leizm.zeroweb.R

/**
 * ⋮ 菜单 sheet 内容（ModalBottomSheet 主体，默认拖拽把手）：新标签页 / 前进 / 书签 /
 * 历史记录 / 下载内容 / 页面键盘 / 设置（版本号尾注，设计稿 v0.1.0）+ 尾部服务状态行
 * （bootstrap 状态保留可见）。每行命中 ≥48dp（NFR-007）。
 */
@Composable
fun MenuSheetContent(
    readyServiceCount: Int,
    nativeVersion: String,
    keyboardRequested: Boolean,
    onGoForward: () -> Unit,
    onNewTab: () -> Unit,
    onOpenBookmarks: () -> Unit,
    onOpenHistory: () -> Unit,
    onOpenDownloads: () -> Unit,
    onToggleKeyboard: () -> Unit,
    onOpenSettings: () -> Unit,
) {
    Column(modifier = Modifier.fillMaxWidth().padding(bottom = 12.dp)) {
        MenuRow(
            icon = {
                Icon(
                    painter = painterResource(R.drawable.ic_add),
                    contentDescription = null, // 装饰性：行文字已含语义
                    modifier = Modifier.size(22.dp),
                    tint = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            },
            label = stringResource(R.string.action_new_tab),
            onClick = onNewTab,
        )
        // 前进：桥上无 nativeCanGoForward（无法判可前进态做禁用），恒可点；
        // 无前进历史时 nativeGoForward 返回 false，无副作用
        MenuRow(
            icon = {
                Icon(
                    painter = painterResource(R.drawable.ic_arrow_forward),
                    contentDescription = null, // 装饰性：行文字已含语义
                    modifier = Modifier.size(22.dp),
                    tint = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            },
            label = stringResource(R.string.action_forward),
            onClick = onGoForward,
        )
        MenuRow(
            icon = {
                Icon(
                    painter = painterResource(R.drawable.ic_bookmark),
                    contentDescription = null, // 装饰性：行文字已含语义
                    modifier = Modifier.size(22.dp),
                    tint = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            },
            label = stringResource(R.string.page_bookmarks),
            onClick = onOpenBookmarks,
        )
        MenuRow(
            icon = {
                Icon(
                    painter = painterResource(R.drawable.ic_history),
                    contentDescription = null, // 装饰性：行文字已含语义
                    modifier = Modifier.size(22.dp),
                    tint = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            },
            label = stringResource(R.string.page_history),
            onClick = onOpenHistory,
        )
        MenuRow(
            icon = {
                Icon(
                    painter = painterResource(R.drawable.ic_download),
                    contentDescription = null, // 装饰性：行文字已含语义
                    modifier = Modifier.size(22.dp),
                    tint = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            },
            label = stringResource(R.string.page_downloads),
            onClick = onOpenDownloads,
        )
        MenuRow(
            icon = {
                Icon(
                    painter = painterResource(R.drawable.ic_keyboard),
                    contentDescription = null, // 装饰性：行文字已含语义
                    modifier = Modifier.size(22.dp),
                    tint = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            },
            label = stringResource(
                if (keyboardRequested) R.string.action_hide_keyboard else R.string.action_keyboard,
            ),
            onClick = onToggleKeyboard,
        )
        // 设置：进入设置页，行尾版本号（设计稿尾注）
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .heightIn(min = 48.dp)
                .clickable(onClick = onOpenSettings)
                .padding(horizontal = 20.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Icon(
                painter = painterResource(R.drawable.ic_settings),
                contentDescription = null, // 装饰性：行文字已含语义
                modifier = Modifier.size(22.dp),
                tint = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            Spacer(Modifier.width(14.dp))
            Text(
                text = stringResource(R.string.menu_settings),
                fontSize = 14.sp,
                color = MaterialTheme.colorScheme.onSurface,
                modifier = Modifier.weight(1f),
            )
            Text(
                text = nativeVersion,
                fontSize = 12.sp,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
        Text(
            text = stringResource(
                if (readyServiceCount == 3) R.string.bootstrap_ready else R.string.bootstrap_starting,
            ),
            fontSize = 12.sp,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 20.dp, vertical = 8.dp),
        )
    }
}

/** 菜单行：48dp 图标 + 文字（设计稿 .mi），命中区 ≥48dp。 */
@Composable
private fun MenuRow(
    icon: @Composable () -> Unit,
    label: String,
    onClick: () -> Unit,
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .heightIn(min = 48.dp)
            .clickable(onClick = onClick)
            .padding(horizontal = 20.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        icon()
        Spacer(Modifier.width(14.dp))
        Text(
            text = label,
            fontSize = 14.sp,
            color = MaterialTheme.colorScheme.onSurface,
        )
    }
}
