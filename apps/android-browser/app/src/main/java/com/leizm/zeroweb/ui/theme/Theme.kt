package com.leizm.zeroweb.ui.theme

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color

/** 亮色 Quiet colorScheme 映射：抬起面统一 surfaceContainer 家族，便于地址药丸/卡片/sheet 同底色。 */
private val LightColors = lightColorScheme(
    primary = QuietLightPrimary,
    onPrimary = QuietLightBackground,
    background = QuietLightBackground,
    onBackground = QuietLightOnSurface,
    surface = QuietLightBackground,
    onSurface = QuietLightOnSurface,
    surfaceVariant = QuietLightSurfaceContainerHighest,
    onSurfaceVariant = QuietLightOnSurfaceVariant,
    // Quiet 为平面单表面语言：关闭 tonal elevation 染色
    surfaceTint = Color.Transparent,
    inverseSurface = QuietLightOnSurface,
    inverseOnSurface = QuietLightBackground,
    error = QuietLightError,
    onError = QuietLightBackground,
    outline = QuietLightOnSurfaceVariant,
    outlineVariant = QuietLightOutlineVariant,
    surfaceDim = QuietLightBackground,
    surfaceBright = QuietLightSurfaceContainerHighest,
    surfaceContainerLowest = QuietLightBackground,
    surfaceContainerLow = QuietLightSurfaceContainerHighest,
    surfaceContainer = QuietLightSurfaceContainerHighest,
    surfaceContainerHigh = QuietLightSurfaceContainerHighest,
    surfaceContainerHighest = QuietLightSurfaceContainerHighest,
)

/** 暗色 Quiet colorScheme 映射：纸白/墨互换，发丝线纸 α10%。 */
private val DarkColors = darkColorScheme(
    primary = QuietDarkPrimary,
    onPrimary = QuietDarkBackground,
    background = QuietDarkBackground,
    onBackground = QuietDarkOnSurface,
    surface = QuietDarkBackground,
    onSurface = QuietDarkOnSurface,
    surfaceVariant = QuietDarkSurfaceContainerHighest,
    onSurfaceVariant = QuietDarkOnSurfaceVariant,
    surfaceTint = Color.Transparent,
    inverseSurface = QuietDarkOnSurface,
    inverseOnSurface = QuietDarkBackground,
    error = QuietDarkError,
    onError = QuietDarkBackground,
    outline = QuietDarkOnSurfaceVariant,
    outlineVariant = QuietDarkOutlineVariant,
    surfaceDim = QuietDarkBackground,
    surfaceBright = QuietDarkSurfaceContainerHighest,
    surfaceContainerLowest = QuietDarkBackground,
    surfaceContainerLow = QuietDarkSurfaceContainerHighest,
    surfaceContainer = QuietDarkSurfaceContainerHighest,
    surfaceContainerHigh = QuietDarkSurfaceContainerHighest,
    surfaceContainerHighest = QuietDarkSurfaceContainerHighest,
)

/**
 * ZeroWeb 应用主题（Quiet 固定色板，无动态取色）；typography/shapes 走 M3 默认。
 */
@Composable
fun ZeroWebTheme(
    darkTheme: Boolean = isSystemInDarkTheme(),
    content: @Composable () -> Unit,
) {
    MaterialTheme(
        colorScheme = if (darkTheme) DarkColors else LightColors,
        content = content,
    )
}

/** 地址药丸锁图标安全态着色（colorScheme 之外的降饱和功能色）。 */
@Composable
fun quietSecureColor(): Color = if (isSystemInDarkTheme()) QuietDarkSecure else QuietLightSecure

/** 地址药丸锁图标不安全态着色。 */
@Composable
fun quietInsecureColor(): Color = if (isSystemInDarkTheme()) QuietDarkInsecure else QuietLightInsecure
