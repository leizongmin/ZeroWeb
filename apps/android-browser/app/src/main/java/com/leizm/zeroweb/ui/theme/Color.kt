package com.leizm.zeroweb.ui.theme

import androidx.compose.ui.graphics.Color

/**
 * Quiet 视觉语言固定色板（与桌面 ChromePalette 同源，
 * 见 design/browser-ui-redesign-android.html token 表）。固定值、关闭动态取色，
 * 保证桌面与 Android 两端品牌一致。
 */

/** 亮色：暖纸单表面 + 抬起面（地址药丸/卡片/sheet）。 */
val QuietLightBackground = Color(0xFFF5F4F1)
val QuietLightSurfaceContainerHighest = Color(0xFFFFFFFF)
/** 主文字 = 唯一强调色（墨）。 */
val QuietLightOnSurface = Color(0xFF1B1A18)
/** 次要文字 / 未激活图标。 */
val QuietLightOnSurfaceVariant = Color(0xFF7A766E)
/** 发丝线：墨 α9%。 */
val QuietLightOutlineVariant = Color(0x171B1A18)
val QuietLightPrimary = Color(0xFF1B1A18)
/** 功能色（降饱和）：崩溃 / 安全 / 不安全。 */
val QuietLightError = Color(0xFFC0392B)
val QuietLightSecure = Color(0xFF237A3C)
val QuietLightInsecure = Color(0xFFA85B0F)

/** 暗色：暖黑单表面（与亮色同权重，token 表翻转）。 */
val QuietDarkBackground = Color(0xFF1C1B19)
val QuietDarkSurfaceContainerHighest = Color(0xFF272623)
val QuietDarkOnSurface = Color(0xFFECEAE6)
val QuietDarkOnSurfaceVariant = Color(0xFF969289)
/** 发丝线：纸 α10%。 */
val QuietDarkOutlineVariant = Color(0x1AECEAE6)
val QuietDarkPrimary = Color(0xFFECEAE6)
val QuietDarkError = Color(0xFFE06052)
val QuietDarkSecure = Color(0xFF4C9F6B)
val QuietDarkInsecure = Color(0xFFD29A4A)
