package com.leizm.zeroweb.ui.components

import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.leizm.zeroweb.R

/**
 * Quiet 底部条（对齐 Chrome 移动版四区）：返回（不可返回置灰） / 主页（新标签） /
 * 标签计数卡（进概览） / ⋮（菜单）。触摸目标（NFR-007 ≥48dp）：每区 = 1/4 屏宽
 * × 56dp 高。侧滑返回手势（BrowserScreen 左缘拖拽）与返回按钮同走 onGoBack。
 */
@Composable
fun QuietBottomBar(
    tabCount: Int,
    canGoBack: Boolean,
    onGoBack: () -> Unit,
    onHome: () -> Unit,
    onOpenTabs: () -> Unit,
    onOpenMenu: () -> Unit,
    modifier: Modifier = Modifier,
) {
    Column(modifier = modifier.fillMaxWidth()) {
        HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant)
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .height(56.dp) // 设计稿底部条固定 56dp（含顶部发丝线）
                .navigationBarsPadding(),
        ) {
            // 返回：Chrome 移动版底栏第一位；不可返回时置灰（点击无效）
            val backDesc = stringResource(R.string.desc_back)
            Box(
                modifier = Modifier
                    .weight(1f)
                    .fillMaxHeight()
                    .clickable(enabled = canGoBack, onClick = onGoBack)
                    .semantics { contentDescription = backDesc },
                contentAlignment = Alignment.Center,
            ) {
                Icon(
                    painter = painterResource(R.drawable.ic_arrow_back),
                    contentDescription = null, // 语义由 contentDescription 承载
                    modifier = Modifier.size(24.dp),
                    tint = if (canGoBack) {
                        MaterialTheme.colorScheme.onSurfaceVariant
                    } else {
                        MaterialTheme.colorScheme.outlineVariant
                    },
                )
            }
            // 主页/新标签：命中区 1/4 屏宽 × 56dp（≥48dp）
            Box(
                modifier = Modifier
                    .weight(1f)
                    .fillMaxHeight()
                    .clickable(onClick = onHome),
                contentAlignment = Alignment.Center,
            ) {
                Icon(
                    painter = painterResource(R.drawable.ic_home),
                    contentDescription = stringResource(R.string.desc_home),
                    modifier = Modifier.size(24.dp),
                    tint = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
            // 标签计数卡：视觉 24×19dp 描边方块，命中区 = 整个分区（48×56dp 起）；
            // 纯图形控件，TalkBack 语义由 contentDescription 承载
            val tabsDesc = stringResource(R.string.desc_tabs)
            Box(
                modifier = Modifier
                    .weight(1f)
                    .fillMaxHeight()
                    .clickable(onClick = onOpenTabs)
                    .semantics { contentDescription = tabsDesc },
                contentAlignment = Alignment.Center,
            ) {
                TabCountCard(count = tabCount)
            }
            // ⋮ 菜单：命中区 1/4 屏宽 × 56dp（≥48dp）
            Box(
                modifier = Modifier
                    .weight(1f)
                    .fillMaxHeight()
                    .clickable(onClick = onOpenMenu),
                contentAlignment = Alignment.Center,
            ) {
                Icon(
                    painter = painterResource(R.drawable.ic_more),
                    contentDescription = stringResource(R.string.desc_menu),
                    modifier = Modifier.size(24.dp),
                    tint = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        }
    }
}

/** Chrome 式标签计数卡：底部条唯一带数字控件；视觉 24×19dp、6dp 圆角、1.5dp 墨色描边。 */
@Composable
private fun TabCountCard(count: Int) {
    Box(
        modifier = Modifier
            .widthIn(min = 24.dp)
            .height(19.dp)
            .border(1.5.dp, MaterialTheme.colorScheme.primary, RoundedCornerShape(6.dp)),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            text = count.toString(),
            fontSize = 11.sp,
            fontWeight = FontWeight.SemiBold,
            color = MaterialTheme.colorScheme.onSurface,
            modifier = Modifier.padding(horizontal = 5.dp),
        )
    }
}
