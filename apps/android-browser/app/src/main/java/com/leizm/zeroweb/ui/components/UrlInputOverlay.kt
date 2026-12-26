package com.leizm.zeroweb.ui.components

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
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
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import android.content.Intent
import com.leizm.zeroweb.BrowserEntry
import com.leizm.zeroweb.R

/** 建议分型（设计稿：搜索词 / 历史 / 书签 / URL）。 */
internal enum class SuggestionKind { SEARCH, HISTORY, BOOKMARK, URL }

internal data class UrlSuggestion(val label: String, val url: String, val kind: SuggestionKind)

/** 前缀匹配现有历史/书签数据源；URL 形态输入先给一条直达建议，无匹配时回落搜索词建议。 */
internal fun buildUrlSuggestions(
    query: String,
    history: List<BrowserEntry>,
    bookmarks: List<BrowserEntry>,
): List<UrlSuggestion> {
    if (query.isBlank()) return emptyList()
    val looksLikeUrl = query.startsWith("http", ignoreCase = true) ||
        query.startsWith("www.", ignoreCase = true) ||
        (!query.contains(' ') && query.contains('.'))
    val result = mutableListOf<UrlSuggestion>()
    val seen = mutableSetOf<String>()
    if (looksLikeUrl) {
        result += UrlSuggestion(query, query, SuggestionKind.URL)
        seen += query
    }
    history.forEach { entry ->
        if (result.size < 6 && seen.add(entry.url) &&
            (entry.title.contains(query, ignoreCase = true) || entry.url.contains(query, ignoreCase = true))
        ) {
            result += UrlSuggestion(entry.displayTitle, entry.url, SuggestionKind.HISTORY)
        }
    }
    bookmarks.forEach { entry ->
        if (result.size < 6 && seen.add(entry.url) &&
            (entry.title.contains(query, ignoreCase = true) || entry.url.contains(query, ignoreCase = true))
        ) {
            result += UrlSuggestion(entry.displayTitle, entry.url, SuggestionKind.BOOKMARK)
        }
    }
    if (result.isEmpty()) result += UrlSuggestion(query, query, SuggestionKind.SEARCH)
    return result
}

/**
 * 地址输入覆盖层（全屏 surface 底），交互对齐 Chrome 移动版：点击地址栏进入时
 * 输入框**默认空**（占位符提示），当前页以独立条目列于其下（站点图标 + 标题 +
 * 域名，行尾分享/复制链接/编辑三个操作——编辑才把当前地址填入输入框）。输入后
 * 切换为常规建议列表（历史/书签/URL/搜索词）。系统返回关闭覆盖层（FR-007 第一层）。
 */
@Composable
fun UrlInputOverlay(
    pageTitle: String,
    pageUrl: String,
    history: List<BrowserEntry>,
    bookmarks: List<BrowserEntry>,
    onDismiss: () -> Unit,
    onSubmit: (String) -> Unit,
) {
    val focusRequester = remember { FocusRequester() }
    val focusManager = LocalFocusManager.current
    // Chrome 模式：进入编辑态输入框为空，当前地址经"当前页"条目或编辑按钮进入
    var text by remember { mutableStateOf("") }
    val suggestions = remember(text, history, bookmarks) {
        buildUrlSuggestions(text.trim(), history, bookmarks)
    }
    // FR-007 第一层：系统返回关闭覆盖层
    BackHandler {
        focusManager.clearFocus()
        onDismiss()
    }
    LaunchedEffect(Unit) { focusRequester.requestFocus() }
    val dismissAndDropFocus = {
        focusManager.clearFocus()
        onDismiss()
    }
    val submit = {
        focusManager.clearFocus()
        val query = text.trim()
        if (query.isEmpty()) onDismiss() else onSubmit(query)
    }
    Column(
        modifier = Modifier
            .fillMaxSize()
            .background(MaterialTheme.colorScheme.surface)
            .statusBarsPadding()
            .imePadding(),
    ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 4.dp, vertical = 4.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            IconButton(onClick = dismissAndDropFocus, modifier = Modifier.size(48.dp)) {
                Icon(
                    painter = painterResource(R.drawable.ic_arrow_back),
                    contentDescription = stringResource(R.string.action_back),
                    tint = MaterialTheme.colorScheme.onSurface,
                )
            }
            // 聚焦态药丸：1.5dp 墨色描边（设计稿 addr 焦点态）
            Box(
                modifier = Modifier
                    .weight(1f)
                    .height(40.dp)
                    .background(
                        MaterialTheme.colorScheme.surfaceContainerHighest,
                        RoundedCornerShape(percent = 50),
                    )
                    .border(
                        1.5.dp,
                        MaterialTheme.colorScheme.primary,
                        RoundedCornerShape(percent = 50),
                    )
                    .padding(horizontal = 14.dp),
                contentAlignment = Alignment.CenterStart,
            ) {
                if (text.isEmpty()) {
                    Text(
                        text = stringResource(R.string.url_input_hint),
                        fontSize = 15.sp,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
                BasicTextField(
                    value = text,
                    onValueChange = { text = it },
                    modifier = Modifier
                        .fillMaxWidth()
                        .focusRequester(focusRequester)
                        .testTag("addressBar"),
                    textStyle = TextStyle(
                        color = MaterialTheme.colorScheme.onSurface,
                        fontSize = 15.sp,
                    ),
                    singleLine = true,
                    keyboardOptions = KeyboardOptions(imeAction = ImeAction.Go),
                    keyboardActions = KeyboardActions(onGo = { submit() }),
                    cursorBrush = SolidColor(MaterialTheme.colorScheme.primary),
                )
            }
            if (text.isNotEmpty()) {
                IconButton(onClick = { text = "" }, modifier = Modifier.size(48.dp)) {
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
        LazyColumn(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 10.dp, vertical = 4.dp),
        ) {
            if (text.isEmpty() && pageUrl.isNotEmpty()) {
                // Chrome 模式的"当前页"条目：行内点击=重开当前地址，行尾
                // 分享/复制链接/编辑三个操作（编辑才把地址填入输入框）
                item {
                    CurrentPageRow(
                        pageTitle = pageTitle,
                        pageUrl = pageUrl,
                        onOpen = {
                            focusManager.clearFocus()
                            onSubmit(pageUrl)
                        },
                        onEdit = { text = pageUrl },
                    )
                }
            }
            items(count = suggestions.size) { index ->
                val suggestion = suggestions[index]
                SuggestionRow(
                    suggestion = suggestion,
                    onOpen = {
                        focusManager.clearFocus()
                        onSubmit(suggestion.url)
                    },
                )
            }
        }
        Spacer(Modifier.weight(1f))
        Text(
            text = stringResource(R.string.url_input_hint_footer),
            fontSize = 11.sp,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier
                .fillMaxWidth()
                .padding(bottom = 10.dp),
            textAlign = TextAlign.Center,
        )
    }
}

/** 域名副行显示：剥掉 scheme 前缀（Chrome 当前页条目同款域名显示）。 */
private fun displayHost(url: String): String =
    url.removePrefix("https://").removePrefix("http://")

@Composable
private fun CurrentPageRow(
    pageTitle: String,
    pageUrl: String,
    onOpen: () -> Unit,
    onEdit: () -> Unit,
) {
    val context = LocalContext.current
    val clipboard = LocalClipboardManager.current
    // 行高 ≥48dp 命中（NFR-007）
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .heightIn(min = 48.dp)
            .clickable(onClick = onOpen)
            .padding(horizontal = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        SuggestionIcon(kind = SuggestionKind.URL)
        Spacer(Modifier.width(12.dp))
        Column(Modifier.weight(1f)) {
            Text(
                text = pageTitle.ifEmpty { displayHost(pageUrl) },
                fontSize = 14.sp,
                color = MaterialTheme.colorScheme.onSurface,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            Text(
                text = displayHost(pageUrl),
                fontSize = 12.sp,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
        IconButton(
            onClick = {
                val send = Intent(Intent.ACTION_SEND).apply {
                    type = "text/plain"
                    putExtra(Intent.EXTRA_TEXT, pageUrl)
                }
                context.startActivity(Intent.createChooser(send, null))
            },
            modifier = Modifier.size(40.dp),
        ) {
            Icon(
                painter = painterResource(R.drawable.ic_share),
                contentDescription = stringResource(R.string.action_share),
                tint = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
        IconButton(
            onClick = { clipboard.setText(AnnotatedString(pageUrl)) },
            modifier = Modifier.size(40.dp),
        ) {
            Icon(
                painter = painterResource(R.drawable.ic_copy),
                contentDescription = stringResource(R.string.action_copy_link),
                tint = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
        IconButton(onClick = onEdit, modifier = Modifier.size(40.dp)) {
            Icon(
                painter = painterResource(R.drawable.ic_edit),
                contentDescription = stringResource(R.string.action_edit_url),
                tint = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
    }
}

@Composable
private fun SuggestionRow(suggestion: UrlSuggestion, onOpen: () -> Unit) {
    // 行高 ≥48dp 命中（NFR-007）
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .heightIn(min = 48.dp)
            .clickable(onClick = onOpen)
            .padding(horizontal = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        SuggestionIcon(kind = suggestion.kind)
        Spacer(Modifier.width(12.dp))
        Text(
            text = suggestion.label,
            fontSize = 14.sp,
            color = MaterialTheme.colorScheme.onSurface,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.weight(1f),
        )
    }
}

/** 建议分型图标：行内装饰（语义由同行文字承载，TalkBack 读文字不重复）。 */
@Composable
private fun SuggestionIcon(kind: SuggestionKind) {
    when (kind) {
        SuggestionKind.SEARCH -> Icon(
            painter = painterResource(R.drawable.ic_search),
            contentDescription = null, // 装饰性：行文字已含语义
            modifier = Modifier.size(20.dp),
            tint = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        SuggestionKind.HISTORY -> Icon(
            painter = painterResource(R.drawable.ic_history),
            contentDescription = null, // 装饰性：行文字已含语义
            modifier = Modifier.size(20.dp),
            tint = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        SuggestionKind.BOOKMARK -> Icon(
            painter = painterResource(R.drawable.ic_bookmark),
            contentDescription = null, // 装饰性：行文字已含语义
            modifier = Modifier.size(20.dp),
            tint = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        SuggestionKind.URL -> Icon(
            painter = painterResource(R.drawable.ic_public),
            contentDescription = null, // 装饰性：行文字已含语义
            modifier = Modifier.size(20.dp),
            tint = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
}
