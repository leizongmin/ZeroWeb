package com.leizm.zeroweb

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

    @JvmStatic
    external fun nativeLatestPageFrame(slot: Int): ByteArray?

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
}
