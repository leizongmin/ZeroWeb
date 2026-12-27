package com.leizm.zeroweb.ui.screens

import android.content.Intent
import com.leizm.zeroweb.BuildConfig
import android.net.Uri
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.leizm.zeroweb.NativeBridge
import com.leizm.zeroweb.R
import com.leizm.zeroweb.ui.components.ErrorBanner
import org.json.JSONObject

/**
 * 设置页（⋮ 菜单进入，系统返回回浏览页）：Android 可配子集经 JNI JSON 面读写
 * （nativeGetSettingsJson / nativeApplySettingsJson，Rust 侧 shell.apply_settings
 * 落盘 settings.json 并即时生效）；版本/服务状态为只读桥面信息。
 */
@Composable
fun SettingsScreen(
    nativeVersion: String,
    readyServiceCount: Int,
    error: String?,
    onBack: () -> Unit,
) {
    // 简单本地状态：进入时读一次，逐项修改即写回（apply 全量 JSON 补丁）
    var settings by remember { mutableStateOf(readSettings()) }
    var searchDialog by remember { mutableStateOf(false) }
    var themeDialog by remember { mutableStateOf(false) }
    var aboutDialog by remember { mutableStateOf(false) }
    val context = LocalContext.current

    val apply: (String, Any?) -> Unit = { key, value ->
        val patch = JSONObject().put(key, value)
        if (NativeBridge.nativeApplySettingsJson(patch.toString())) {
            settings = readSettings()
            // 页面缩放经 viewport density 生效：重建 Activity 重走 attach 全链
            if (key == "pageZoom") (context as? android.app.Activity)?.recreate()
        }
    }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .background(MaterialTheme.colorScheme.background)
            .statusBarsPadding()
            .verticalScroll(rememberScrollState()),
    ) {
        // 页头：返回（48×48dp 命中）+ 标题
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .heightIn(min = 48.dp)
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
                text = stringResource(R.string.menu_settings),
                fontSize = 15.sp,
                fontWeight = FontWeight.SemiBold,
                color = MaterialTheme.colorScheme.onSurface,
                modifier = Modifier
                    .weight(1f)
                    .padding(horizontal = 10.dp),
            )
        }
        HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant)
        ErrorBanner(error)
        SettingsRow(
            label = stringResource(R.string.row_version),
            // 刀㊼：构建身份（版本+commit+时间）——nativeVersion 的里程碑标签（M2）
            // 是内部遗留代号，不进版本行
            value = "v" + BuildConfig.VERSION_NAME + " · " + BuildConfig.BUILD_COMMIT + " · " + BuildConfig.BUILD_TIME,
        )
        HorizontalDivider(
            modifier = Modifier.padding(horizontal = 16.dp),
            color = MaterialTheme.colorScheme.outlineVariant,
        )
        SettingsRow(
            label = stringResource(R.string.row_service_status),
            value = stringResource(
                if (readyServiceCount >= 3) R.string.bootstrap_ready else R.string.bootstrap_starting,
            ),
        )
        HorizontalDivider(
            modifier = Modifier.padding(horizontal = 16.dp),
            color = MaterialTheme.colorScheme.outlineVariant,
        )

        // 搜索引擎（单选：Google / Bing / DuckDuckGo / 百度）
        SettingsRow(
            label = stringResource(R.string.settings_search_engine),
            value = settings.optString("searchEngine", "Bing"),
            onClick = { searchDialog = true },
        )
        HorizontalDivider(
            modifier = Modifier.padding(horizontal = 16.dp),
            color = MaterialTheme.colorScheme.outlineVariant,
        )
        // 深色模式三态
        SettingsRow(
            label = stringResource(R.string.settings_color_theme),
            value = when (settings.optString("colorTheme", "auto")) {
                "light" -> stringResource(R.string.settings_theme_light)
                "dark" -> stringResource(R.string.settings_theme_dark)
                else -> stringResource(R.string.settings_theme_auto)
            },
            onClick = { themeDialog = true },
        )
        HorizontalDivider(
            modifier = Modifier.padding(horizontal = 16.dp),
            color = MaterialTheme.colorScheme.outlineVariant,
        )
        // 页面缩放（0.25–5.0，±0.1 步进）
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .heightIn(min = 48.dp)
                .padding(horizontal = 16.dp, vertical = 12.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                text = stringResource(R.string.settings_page_zoom),
                fontSize = 14.sp,
                color = MaterialTheme.colorScheme.onSurface,
                modifier = Modifier.weight(1f),
            )
            IconButton(
                onClick = {
                    val current = settings.optDouble("pageZoom", 1.0)
                    apply("pageZoom", (current - 0.1).coerceAtLeast(0.25))
                },
                modifier = Modifier.size(40.dp),
            ) { Text("-", fontSize = 18.sp) }
            Text(
                text = "${(settings.optDouble("pageZoom", 1.0) * 100).toInt()}%",
                fontSize = 12.sp,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.padding(horizontal = 8.dp),
            )
            IconButton(
                onClick = {
                    val current = settings.optDouble("pageZoom", 1.0)
                    apply("pageZoom", (current + 0.1).coerceAtMost(5.0))
                },
                modifier = Modifier.size(40.dp),
            ) { Text("+", fontSize = 18.sp) }
        }
        HorizontalDivider(
            modifier = Modifier.padding(horizontal = 16.dp),
            color = MaterialTheme.colorScheme.outlineVariant,
        )
        // JavaScript 开关
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .heightIn(min = 48.dp)
                .padding(horizontal = 16.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Column(Modifier.weight(1f)) {
                Text(
                    text = stringResource(R.string.settings_javascript),
                    fontSize = 14.sp,
                    color = MaterialTheme.colorScheme.onSurface,
                )
            }
            Switch(
                checked = settings.optBoolean("javascriptEnabled", true),
                onCheckedChange = { enabled -> apply("javascriptEnabled", enabled) },
            )
        }
        HorizontalDivider(
            modifier = Modifier.padding(horizontal = 16.dp),
            color = MaterialTheme.colorScheme.outlineVariant,
        )
        // 主页 URL
        SettingsRow(
            label = stringResource(R.string.settings_home_url),
            value = settings.optString("homeUrl", ""),
        )
        HorizontalDivider(
            modifier = Modifier.padding(horizontal = 16.dp),
            color = MaterialTheme.colorScheme.outlineVariant,
        )
        // 清除浏览数据（历史）
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .heightIn(min = 48.dp)
                .clickable {
                    NativeBridge.nativeClearHistory()
                }
                .padding(horizontal = 16.dp, vertical = 12.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                text = stringResource(R.string.settings_clear_history),
                fontSize = 14.sp,
                color = MaterialTheme.colorScheme.primary,
            )
        }
        HorizontalDivider(
            modifier = Modifier.padding(horizontal = 16.dp),
            color = MaterialTheme.colorScheme.outlineVariant,
        )
        // 关于 ZeroWeb：介绍 + 官网/项目地址
        SettingsRow(
            label = stringResource(R.string.about_title),
            value = stringResource(R.string.about_row_subtitle),
            onClick = { aboutDialog = true },
        )

        if (searchDialog) {
            RadioOptionDialog(
                title = stringResource(R.string.settings_search_engine),
                options = listOf(
                    "Google" to "Google",
                    "Bing" to "Bing",
                    "DuckDuckGo" to "DuckDuckGo",
                    "Baidu" to stringResource(R.string.settings_engine_baidu),
                ),
                selected = settings.optString("searchEngine", "Bing"),
                onSelect = { value ->
                    searchDialog = false
                    apply("searchEngine", value)
                },
                onDismiss = { searchDialog = false },
            )
        }
        if (themeDialog) {
            RadioOptionDialog(
                title = stringResource(R.string.settings_color_theme),
                options = listOf(
                    "auto" to stringResource(R.string.settings_theme_auto),
                    "light" to stringResource(R.string.settings_theme_light),
                    "dark" to stringResource(R.string.settings_theme_dark),
                ),
                selected = settings.optString("colorTheme", "auto"),
                onSelect = { value ->
                    themeDialog = false
                    apply("colorTheme", value)
                },
                onDismiss = { themeDialog = false },
            )
        }
        if (aboutDialog) {
            AboutDialog(onDismiss = { aboutDialog = false })
        }
    }
}

private fun readSettings(): JSONObject = runCatching {
    JSONObject(NativeBridge.nativeGetSettingsJson())
}.getOrDefault(JSONObject())

/** 关于 ZeroWeb 对话框：项目介绍 + 官网/仓库链接（系统浏览器打开）。 */
@Composable
private fun AboutDialog(onDismiss: () -> Unit) {
    androidx.compose.material3.AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(text = stringResource(R.string.about_title), fontSize = 16.sp) },
        text = {
            Column {
                // 刀㊼：构建身份可见化——commit hash + 构建时间（防旧包假验证）
                Text(
                    text = "v" + BuildConfig.VERSION_NAME + " · " +
                        BuildConfig.BUILD_COMMIT + " · " + BuildConfig.BUILD_TIME,
                    fontSize = 12.sp,
                    color = MaterialTheme.colorScheme.primary,
                    modifier = Modifier.padding(bottom = 8.dp),
                )
                Text(
                    text = stringResource(R.string.about_body),
                    fontSize = 13.sp,
                    color = MaterialTheme.colorScheme.onSurface,
                )
                Text(
                    text = stringResource(R.string.about_disclaimer),
                    fontSize = 12.sp,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.padding(top = 8.dp),
                )
                AboutLinkRow(
                    label = stringResource(R.string.about_website_label),
                    url = stringResource(R.string.about_website_url),
                )
                AboutLinkRow(
                    label = stringResource(R.string.about_repo_label),
                    url = stringResource(R.string.about_repo_url),
                )
            }
        },
        confirmButton = {},
        dismissButton = {
            androidx.compose.material3.TextButton(onClick = onDismiss) {
                Text(stringResource(R.string.action_cancel))
            }
        },
    )
}

/** 关于对话框链接行：ACTION_VIEW 交给系统打开，无需应用内导航回调。 */
@Composable
private fun AboutLinkRow(label: String, url: String) {
    val context = LocalContext.current
    Text(
        text = "$label · $url",
        fontSize = 13.sp,
        fontWeight = FontWeight.Medium,
        color = MaterialTheme.colorScheme.primary,
        modifier = Modifier
            .fillMaxWidth()
            .heightIn(min = 40.dp)
            .clickable {
                runCatching {
                    context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(url)))
                }
            }
            .padding(vertical = 10.dp),
    )
}

/** 单选对话框（Quiet 列表行样式）：value 为写回设置的键值，label 为显示文本。 */
@Composable
private fun RadioOptionDialog(
    title: String,
    options: List<Pair<String, String>>,
    selected: String,
    onSelect: (String) -> Unit,
    onDismiss: () -> Unit,
) {
    androidx.compose.material3.AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(text = title, fontSize = 16.sp) },
        text = {
            Column {
                options.forEach { (value, label) ->
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .heightIn(min = 48.dp)
                            .clickable { onSelect(value) }
                            .padding(horizontal = 8.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        androidx.compose.material3.RadioButton(
                            selected = value == selected,
                            onClick = { onSelect(value) },
                        )
                        Text(
                            text = label,
                            fontSize = 14.sp,
                            color = MaterialTheme.colorScheme.onSurface,
                        )
                    }
                }
            }
        },
        confirmButton = {},
        dismissButton = {
            androidx.compose.material3.TextButton(onClick = onDismiss) {
                Text(stringResource(R.string.action_cancel))
            }
        },
    )
}

/** 设置行（Quiet 列表行样式，48dp 起行高）：主文字 + 次要值；onClick 可空=可点行。 */
@Composable
private fun SettingsRow(label: String, value: String, onClick: (() -> Unit)? = null) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .heightIn(min = 48.dp)
            .then(if (onClick != null) Modifier.clickable(onClick = onClick) else Modifier)
            .padding(horizontal = 16.dp, vertical = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            text = label,
            fontSize = 14.sp,
            color = MaterialTheme.colorScheme.onSurface,
            modifier = Modifier.weight(1f),
        )
        Text(
            text = value,
            fontSize = 12.sp,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.weight(1f),
            textAlign = androidx.compose.ui.text.style.TextAlign.End,
        )
    }
}
