package com.velvet.tv.theme

import android.provider.Settings
import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.animation.core.SpringSpec
import androidx.compose.animation.core.spring
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.remember
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.tv.material3.ExperimentalTvMaterial3Api
import androidx.tv.material3.MaterialTheme
import androidx.tv.material3.Typography
import androidx.tv.material3.darkColorScheme

// Pure monochrome OLED cinema tokens (M11.2 — 1920x1080 @ 320dpi = 960x540dp)
val VelvetPureBlack = Color(0xFF000000)    // Android TV OLED root canvas & hero fade base
val VelvetObsidian = Color(0xFF08080B)     // Cinema obsidian surface theme
val VelvetGraphite = Color(0xFF101116)     // Graphite slate surface theme
val VelvetCanvas = Color(0xFF000000)       // True OLED #000000 canvas
val VelvetSurface = Color(0xFF0C0C0F)      // Elevated base surface
val VelvetElevated = Color(0xFF141418)     // Card & placeholder surface

// Reserved ONLY for minimal playback progress bar & tiny brand V mark
val VelvetRed = Color(0xFFE50914)

// Legacy aliases kept monochrome to kill accent clutter
val VelvetFocusBlue = Color(0xFFFFFFFF)
val VelvetAccent = Color(0xFFFFFFFF)

val VelvetLive = Color(0xFF34D399)         // Positive / Live / Kids badge
val VelvetStar = Color(0xFFFFC857)         // IMDb / TMDB rating badge
val VelvetFg = Color(0xFFFFFFFF)           // Primary text & primary CTAs
val VelvetWarmWhite = Color(0xFFF6F5F3)    // Warm white text
val VelvetSecondaryText = Color(0xFFE5E5EA)// Crisp readable secondary copy
val VelvetMuted = Color(0xFFB0AEB8)        // Secondary copy, inactive rail icons
val VelvetFaint = Color(0xFF7A7882)        // Captions, hints, metadata

// Translucent layered frosted glass tokens (rgba(255,255,255,0.06..0.18))
val VelvetGlassSubtle = Color(0x0FFFFFFF)   // rgba(255,255,255,0.06)
val VelvetGlassChip = Color(0x14FFFFFF)     // rgba(255,255,255,0.08)
val VelvetGlassBorder = Color(0x1AFFFFFF)   // rgba(255,255,255,0.10)
val VelvetSecondaryFill = Color(0x1AFFFFFF) // rgba(255,255,255,0.10)
val VelvetActivePillFill = Color(0x24FFFFFF)// rgba(255,255,255,0.14)
val VelvetFocusFill = Color(0x26FFFFFF)     // rgba(255,255,255,0.15) soft gliding fill
val VelvetFocusPillFill = Color(0x2BFFFFFF) // rgba(255,255,255,0.17)
val VelvetFocusRing = Color(0xCCFFFFFF)     // Crisp subtle white focus ring (80%)
val VelvetFocusRingSoft = Color(0x8CFFFFFF) // Soft translucent white focus ring (55%)
val VelvetFocusHalo = Color(0x47FFFFFF)     // Soft white elevation halo

val VelvetPopoverGlass = Color(0xBF0C0C10)  // Translucent dark frosted popover
val VelvetPopoverBorder = Color(0x22FFFFFF) // rgba(255,255,255,0.13)
val VelvetModalGlass = Color(0xD40D0D12)    // Translucent dark frosted modal
val VelvetModalBorder = Color(0x1FFFFFFF)   // rgba(255,255,255,0.12)

// Legacy glass surface aliases
val VelvetGlass = Color(0xB8141418)
val VelvetGlassStrong = Color(0xCC0E0E12)

// Corner radii tokens — modern ~8-10dp gliding focus highlight
val FocusCornerRadius = 9.dp
val CardRadius = 9.dp
val ButtonRadius = 9.dp
val PopoverRadius = 14.dp
val ModalRadius = 16.dp
val PillRadius = 999.dp

// TV Overscan Safe Margins (1920x1080 @ 320dpi = 960x540dp -> 48px X / 28px Y)
val TvSafeMarginX = 24.dp
val TvSafeMarginY = 14.dp

// Motion & D-Pad Focus tokens
val VelvetEaseOut = CubicBezierEasing(0.23f, 1f, 0.32f, 1f)
val VelvetGlassEasing = VelvetEaseOut
const val VelvetFocusScale = 1.04f
val VelvetFocusBorderWidth = 1.75.dp
const val VelvetFocusDurationMs = 140
val VelvetHighlightSpring: SpringSpec<Dp> = spring(
    dampingRatio = 0.85f,
    stiffness = 420f,
)
val VelvetFocusFloatSpring: SpringSpec<Float> = spring(
    dampingRatio = 0.85f,
    stiffness = 420f,
)

val LocalVelvetSurfaceTheme = compositionLocalOf { "pure_black" }
val LocalVelvetAccentColor = compositionLocalOf { VelvetFg }
val LocalVelvetUiScale = compositionLocalOf { 1f }
val LocalVelvetReduceMotion = compositionLocalOf { false }

fun surfaceCanvasColor(surfaceTheme: String): Color = when (surfaceTheme) {
    "cinema_obsidian" -> VelvetObsidian
    "graphite_slate" -> VelvetGraphite
    else -> VelvetPureBlack
}

fun parseHexColorOrDefault(hex: String?, fallback: Color = VelvetFg): Color {
    val clean = hex?.trim()?.removePrefix("#").orEmpty()
    if (clean.length != 6 && clean.length != 8) return fallback
    val value = clean.toLongOrNull(16) ?: return fallback
    val argb = if (clean.length == 6) value or 0xFF000000L else value
    return Color(argb.toInt())
}

fun resolveReduceMotion(mode: String, systemAnimatorScale: Float = 1f): Boolean = when (mode.trim().lowercase()) {
    "on" -> true
    "off" -> false
    else -> systemAnimatorScale == 0f
}

private fun contrastingOnColor(bg: Color): Color {
    val luminance = 0.299f * bg.red + 0.587f * bg.green + 0.114f * bg.blue
    return if (luminance > 0.52f) VelvetPureBlack else VelvetFg
}

@OptIn(ExperimentalTvMaterial3Api::class)
private val VelvetColorScheme = darkColorScheme(
    primary = VelvetFg,
    onPrimary = VelvetPureBlack,
    primaryContainer = VelvetElevated,
    onPrimaryContainer = VelvetFg,
    secondary = VelvetFg,
    onSecondary = VelvetPureBlack,
    secondaryContainer = VelvetSurface,
    onSecondaryContainer = VelvetFg,
    tertiary = VelvetStar,
    onTertiary = VelvetPureBlack,
    background = VelvetCanvas,
    onBackground = VelvetFg,
    surface = VelvetSurface,
    onSurface = VelvetFg,
    surfaceVariant = VelvetElevated,
    onSurfaceVariant = VelvetMuted,
    border = VelvetGlassBorder,
    borderVariant = VelvetFaint,
)

@OptIn(ExperimentalTvMaterial3Api::class)
private val VelvetTypography = Typography(
    displayLarge = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.ExtraBold,
        fontSize = 44.sp,
        lineHeight = 50.sp,
        letterSpacing = (-0.8).sp,
        color = VelvetFg,
    ),
    displayMedium = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.Bold,
        fontSize = 34.sp,
        lineHeight = 40.sp,
        letterSpacing = (-0.5).sp,
        color = VelvetFg,
    ),
    headlineMedium = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.Bold,
        fontSize = 24.sp,
        lineHeight = 30.sp,
        letterSpacing = (-0.3).sp,
        color = VelvetFg,
    ),
    titleLarge = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.SemiBold,
        fontSize = 20.sp,
        lineHeight = 26.sp,
        color = VelvetFg,
    ),
    titleMedium = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.SemiBold,
        fontSize = 16.sp,
        lineHeight = 22.sp,
        color = VelvetFg,
    ),
    bodyLarge = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.Normal,
        fontSize = 16.sp,
        lineHeight = 23.sp,
        color = VelvetMuted,
    ),
    bodyMedium = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.Normal,
        fontSize = 14.sp,
        lineHeight = 20.sp,
        color = VelvetMuted,
    ),
    labelLarge = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.SemiBold,
        fontSize = 14.sp,
        lineHeight = 18.sp,
        color = VelvetFg,
    ),
    labelMedium = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.Medium,
        fontSize = 12.sp,
        lineHeight = 16.sp,
        color = VelvetMuted,
    ),
    labelSmall = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.Medium,
        fontSize = 11.sp,
        lineHeight = 14.sp,
        color = VelvetFaint,
    ),
)

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
fun VelvetTvTheme(
    surfaceTheme: String = "pure_black",
    accentColorHex: String = "#FFFFFF",
    uiScalePct: Int = 100,
    reduceMotionMode: String = "auto",
    content: @Composable () -> Unit,
) {
    val context = LocalContext.current
    val baseDensity = LocalDensity.current
    val bg = surfaceCanvasColor(surfaceTheme)
    val surface = when (surfaceTheme) {
        "cinema_obsidian" -> Color(0xFF101016)
        "graphite_slate" -> Color(0xFF181A22)
        else -> VelvetSurface
    }
    val elevated = when (surfaceTheme) {
        "cinema_obsidian" -> Color(0xFF181822)
        "graphite_slate" -> Color(0xFF21242E)
        else -> VelvetElevated
    }
    val accent = remember(accentColorHex) { parseHexColorOrDefault(accentColorHex, VelvetFg) }
    val onAccent = remember(accent) { contrastingOnColor(accent) }
    val uiScale = remember(uiScalePct) { (uiScalePct.toFloat() / 100f).coerceIn(0.85f, 1.30f) }
    val systemAnimScale = remember(context, reduceMotionMode) {
        if (reduceMotionMode.equals("auto", ignoreCase = true)) {
            runCatching {
                Settings.Global.getFloat(
                    context.contentResolver,
                    Settings.Global.ANIMATOR_DURATION_SCALE,
                    1f,
                )
            }.getOrDefault(1f)
        } else {
            1f
        }
    }
    val reduceMotion = remember(reduceMotionMode, systemAnimScale) {
        resolveReduceMotion(reduceMotionMode, systemAnimScale)
    }
    val scaledDensity = remember(baseDensity, uiScale) {
        Density(density = baseDensity.density, fontScale = baseDensity.fontScale * uiScale)
    }
    val scheme = remember(bg, surface, elevated, accent, onAccent) {
        VelvetColorScheme.copy(
            primary = accent,
            onPrimary = onAccent,
            secondary = accent,
            onSecondary = onAccent,
            background = bg,
            surface = surface,
            surfaceVariant = elevated,
            primaryContainer = elevated,
            secondaryContainer = surface,
        )
    }
    CompositionLocalProvider(
        LocalVelvetSurfaceTheme provides surfaceTheme,
        LocalVelvetAccentColor provides accent,
        LocalVelvetUiScale provides uiScale,
        LocalVelvetReduceMotion provides reduceMotion,
        LocalDensity provides scaledDensity,
    ) {
        MaterialTheme(
            colorScheme = scheme,
            typography = VelvetTypography,
            content = content,
        )
    }
}
