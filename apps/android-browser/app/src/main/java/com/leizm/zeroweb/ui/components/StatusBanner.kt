package com.leizm.zeroweb.ui.components

import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

/** 错误横幅：bootstrap/快照/导出等既有错误文本（文案均来自 string 资源，不含敏感数据）。 */
@Composable
fun ErrorBanner(error: String?, modifier: Modifier = Modifier) {
    if (error == null) return
    Text(
        text = error,
        color = MaterialTheme.colorScheme.error,
        fontSize = 12.sp,
        maxLines = 2,
        overflow = TextOverflow.Ellipsis,
        modifier = modifier
            .fillMaxWidth()
            .padding(horizontal = 16.dp, vertical = 6.dp),
    )
}
