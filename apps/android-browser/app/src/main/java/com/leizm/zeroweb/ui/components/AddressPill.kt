package com.leizm.zeroweb.ui.components

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.leizm.zeroweb.R
import com.leizm.zeroweb.ui.theme.quietInsecureColor
import com.leizm.zeroweb.ui.theme.quietSecureColor

/**
 * 顶部地址药丸（设计稿 40dp 全圆角）：锁图标按安全态着色 + URL 单行省略 + 刷新 + 收藏；
 * 加载中药丸下缘 2dp 墨色进度条。药丸整体点按 → UrlInputOverlay。
 * 命中区：药丸外包裹 48dp 高容器（NFR-007）；药丸内刷新/收藏按钮受 40dp 药丸高度约束，
 * 命中 40×40dp（偏差已在交付说明报告）。
 */
@Composable
fun AddressPill(
    url: String?,
    bookmarked: Boolean,
    isLoading: Boolean,
    onOpenInput: () -> Unit,
    onRefresh: () -> Unit,
    onToggleBookmark: () -> Unit,
    modifier: Modifier = Modifier,
) {
    // 展示层安全态判定：HTTPS = 安全（绿），其余 = 不安全（琥珀）；快照暂无安全字段（RFC NFR-004 校验仍在 native 边界）
    val secure = url?.startsWith("https://", ignoreCase = true) == true
    // 48dp 命中外包裹（视觉药丸 40dp 居中）
    Box(
        modifier = modifier
            .fillMaxWidth()
            .heightIn(min = 48.dp),
        contentAlignment = Alignment.Center,
    ) {
        Box(
            modifier = Modifier
                .fillMaxWidth()
                .height(40.dp) // 设计稿药丸 40dp 全圆角
                .background(MaterialTheme.colorScheme.surfaceContainerHighest, RoundedCornerShape(percent = 50))
                .border(1.dp, MaterialTheme.colorScheme.outlineVariant, RoundedCornerShape(percent = 50))
                .clickable(onClick = onOpenInput),
        ) {
            Row(
                modifier = Modifier
                    .fillMaxSize()
                    .padding(horizontal = 6.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                if (url != null) {
                    Icon(
                        painter = painterResource(R.drawable.ic_lock),
                        contentDescription = stringResource(
                            if (secure) R.string.desc_secure_connection else R.string.desc_insecure_connection,
                        ),
                        modifier = Modifier
                            .padding(start = 8.dp)
                            .size(18.dp),
                        tint = if (secure) quietSecureColor() else quietInsecureColor(),
                    )
                    Spacer(Modifier.width(8.dp))
                    Text(
                        text = url,
                        fontSize = 13.sp,
                        color = MaterialTheme.colorScheme.onSurface,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.weight(1f),
                    )
                } else {
                    Text(
                        text = stringResource(R.string.url_input_hint),
                        fontSize = 13.sp,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.weight(1f),
                    )
                }
                IconButton(onClick = onRefresh, modifier = Modifier.size(40.dp)) {
                    Icon(
                        painter = painterResource(R.drawable.ic_refresh),
                        contentDescription = stringResource(R.string.desc_refresh),
                        modifier = Modifier.size(20.dp),
                        tint = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
                IconButton(onClick = onToggleBookmark, modifier = Modifier.size(40.dp)) {
                    Icon(
                        painter = painterResource(
                            if (bookmarked) R.drawable.ic_star_filled else R.drawable.ic_star,
                        ),
                        contentDescription = stringResource(
                            if (bookmarked) R.string.action_bookmarked else R.string.action_bookmark,
                        ),
                        modifier = Modifier.size(20.dp),
                        tint = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
            }
            if (isLoading) {
                // 加载中：药丸下缘 2dp 墨色进度条（快照无比例字段，取不定态指示）
                LinearProgressIndicator(
                    modifier = Modifier
                        .fillMaxWidth()
                        .height(2.dp)
                        .align(Alignment.BottomCenter),
                    color = MaterialTheme.colorScheme.primary,
                    trackColor = Color.Transparent,
                )
            }
        }
    }
}
