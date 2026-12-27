package com.leizm.zeroweb

import android.graphics.Bitmap

/** JNI boundary for the Rust browser host library. */
object NativeBridge {
    init {
        System.loadLibrary("zero_android_browser")
    }

    @JvmStatic
    external fun nativeVersion(): String

    @JvmStatic
    external fun nativeRendererLinked(): Boolean

    @JvmStatic
    external fun nativeLoadProfile(root: String): String

    @JvmStatic
    external fun nativeBrowserSnapshot(): String

    @JvmStatic
    external fun nativeNavigate(url: String): Boolean

    @JvmStatic
    external fun nativeNewTab(): Boolean

    @JvmStatic
    external fun nativeNewTabWithUrl(url: String): Boolean

    @JvmStatic
    external fun nativeCloseTab(id: Long): Boolean

    @JvmStatic
    external fun nativeSelectTab(id: Long): Boolean

    @JvmStatic
    external fun nativeGoBack(): Boolean

    @JvmStatic
    external fun nativeGoForward(): Boolean

    /** 活动标签导航栈是否可后退/前进（R4a：MenuSheet 前进行启用态数据源之一）。 */
    @JvmStatic
    external fun nativeCanGoBack(): Boolean

    @JvmStatic
    external fun nativeCanGoForward(): Boolean

    /**
     * 恢复渲染装载口：向 renderer 重发活动标签当前 URL，shell 侧不新增历史条目
     * （attach 补导航/断连恢复/撤销恢复共用；地址栏用户输入仍走 [nativeNavigate]）。
     */
    @JvmStatic
    external fun nativeLoadActiveTab(): Boolean

    /** 上报 prefers-color-scheme 并广播到所有已附着 renderer 槽（uimode 变化时调用）。 */
    @JvmStatic
    external fun nativeSetColorScheme(dark: Boolean)

    @JvmStatic
    external fun nativeToggleBookmark(): Boolean

    @JvmStatic
    external fun nativeRemoveBookmark(url: String): Boolean

    @JvmStatic
    external fun nativeClearHistory(): Boolean

    @JvmStatic
    external fun nativeStartRole(role: String): Boolean

    @JvmStatic
    external fun nativeIsRendererAttached(slot: Int): Boolean

    @JvmStatic
    external fun nativeRunRole(role: String, slot: Int, fd: Int): Boolean

    @JvmStatic
    external fun nativeAttachCompositor(fd: Int, width: Int, height: Int): Boolean

    @JvmStatic
    external fun nativeDetachCompositor(): Boolean

    @JvmStatic
    external fun nativeCompositorTestFrame(width: Int, height: Int): ByteArray?

    @JvmStatic
    external fun nativeAttachRenderer(slot: Int, fd: Int, width: Int, height: Int, density: Float): Boolean

    /** 更新活动槽页面视口（CSS 宽高 + 密度）：宿主按可见内容区实测尺寸注入，触发重排。 */
    @JvmStatic
    external fun nativeSetViewport(slot: Int, width: Int, height: Int, density: Float): Boolean

    @JvmStatic
    external fun nativeLatestPageFrame(slot: Int): ByteArray?

    /** 最新页面帧尺寸打包值 `(width shl 32) or height`，无帧为 -1。 */
    @JvmStatic
    external fun nativePageFrameSize(slot: Int): Long

    /** 把槽最新帧 RGBA 直接拷入同尺寸 Bitmap（jnigraphics），省去 byte[] 中转。 */
    @JvmStatic
    external fun nativeCopyPageFrameToBitmap(slot: Int, bitmap: Bitmap): Boolean

    /** 槽最新帧版本号（帧到达即递增）：轮询感知新帧再拉像素，避免固定延迟窗口竞态。 */
    @JvmStatic
    external fun nativePageFrameVersion(slot: Int): Long

    /** 活动标签当前滚动偏移（宿主驱动滚动状态；页首 ≤0 允许下拉刷新）。 */
    @JvmStatic
    external fun nativePageScrollY(): Float

    @JvmStatic
    external fun nativeScroll(deltaY: Float): Boolean

    @JvmStatic
    external fun nativePageTap(normX: Float, normY: Float): Boolean

    @JvmStatic
    external fun nativePageText(text: String): Boolean

    @JvmStatic
    external fun nativePageKey(key: String): Boolean

    @JvmStatic
    external fun nativeProbeDecoder(fd: Int): Boolean

    @JvmStatic
    external fun nativeProbeCompositor(fd: Int): Boolean

    /** 设置 JSON 汇总（搜索引擎/深色三态/页面缩放/JS 开关/主页；Android 可配子集）。 */
    @JvmStatic
    external fun nativeGetSettingsJson(): String

    /** 设置补丁（JSON 只含要改的键），经 shell.apply_settings 生效并落盘。 */
    @JvmStatic
    external fun nativeApplySettingsJson(json: String): Boolean
}
