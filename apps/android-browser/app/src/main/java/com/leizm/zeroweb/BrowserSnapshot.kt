package com.leizm.zeroweb

import org.json.JSONObject

/**
 * Rust facade 快照 DTO（IF-002）：由 MainActivity.applySnapshot 反序列化，
 * Rust serde 类型是权威 schema，Kotlin 侧只读消费，不维护第二套业务状态（RFC §6.1）。
 * 解析逻辑自 MainActivity.kt 原样迁出，行为不变。
 */

/** 标签条目（快照内）；displayTitle 回落顺序：标题 → URL → 无题占位。 */
data class BrowserTab(val id: Long, val url: String?, val title: String?, val rendererSlot: Int?) {
    fun displayTitle(fallback: String): String = title ?: url ?: fallback
}

/** 书签/历史条目。 */
data class BrowserEntry(val title: String, val url: String) {
    val displayTitle: String get() = if (title.isBlank()) url else title
}

/** 下载条目（state 为 facade 枚举字符串，如 Completed/Failed）。 */
data class BrowserDownload(val id: Long, val filename: String, val url: String, val state: String)

/** 浏览器状态快照（chrome 所需字段，IF-002）。 */
data class BrowserSnapshot(
    val activeTabId: Long?,
    val activeRendererSlot: Int?,
    /** 活动标签是否可后退/前进（Rust Tab::can_go_back/can_go_forward，导航按钮启用态）。 */
    val canGoBack: Boolean,
    val canGoForward: Boolean,
    val tabs: List<BrowserTab>,
    val bookmarked: Boolean,
    val bookmarkCount: Int,
    val historyCount: Int,
    val downloadCount: Int,
    val bookmarks: List<BrowserEntry>,
    val history: List<BrowserEntry>,
    val downloads: List<BrowserDownload>,
) {
    companion object {
        fun empty() =
            BrowserSnapshot(null, null, false, false, emptyList(), false, 0, 0, 0, emptyList(), emptyList(), emptyList())

        fun fromJson(raw: String): BrowserSnapshot {
            val json = JSONObject(raw)
            check(!json.has("error")) { json.getString("error") }
            val tabs = json.getJSONArray("tabs")
            return BrowserSnapshot(
                activeTabId = if (json.isNull("activeTabId")) null else json.getLong("activeTabId"),
                activeRendererSlot = if (json.isNull("activeRendererSlot")) null else json.getInt("activeRendererSlot"),
                canGoBack = json.optBoolean("canGoBack"),
                canGoForward = json.optBoolean("canGoForward"),
                tabs = List(tabs.length()) { index ->
                    val tab = tabs.getJSONObject(index)
                    BrowserTab(
                        id = tab.getLong("id"),
                        url = if (tab.isNull("url")) null else tab.getString("url"),
                        title = if (tab.isNull("title")) null else tab.getString("title"),
                        rendererSlot = if (tab.isNull("rendererSlot")) null else tab.getInt("rendererSlot"),
                    )
                },
                bookmarked = json.getBoolean("bookmarked"),
                bookmarkCount = json.getInt("bookmarkCount"),
                historyCount = json.getInt("historyCount"),
                downloadCount = json.getInt("downloadCount"),
                bookmarks = parseEntries(json, "bookmarks"),
                history = parseEntries(json, "history"),
                downloads = parseDownloads(json),
            )
        }

        private fun parseEntries(snapshot: JSONObject, key: String): List<BrowserEntry> {
            val entries = snapshot.getJSONArray(key)
            return List(entries.length()) { index ->
                val entry = entries.getJSONObject(index)
                BrowserEntry(entry.getString("title"), entry.getString("url"))
            }
        }

        private fun parseDownloads(snapshot: JSONObject): List<BrowserDownload> {
            val downloads = snapshot.getJSONArray("downloads")
            return List(downloads.length()) { index ->
                val download = downloads.getJSONObject(index)
                BrowserDownload(
                    id = download.getLong("id"),
                    filename = download.getString("filename"),
                    url = download.getString("url"),
                    state = download.getString("state"),
                )
            }
        }
    }
}
