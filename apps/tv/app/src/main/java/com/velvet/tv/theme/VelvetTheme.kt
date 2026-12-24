package com.velvet.tv.theme

import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.tv.material3.ExperimentalTvMaterial3Api
import androidx.tv.material3.MaterialTheme
import androidx.tv.material3.Typography
import androidx.tv.material3.darkColorScheme

// Core OLED design tokens from docs/essentials/DESIGN_SYSTEM.md (M11 finalized)
val VelvetPureBlack = Color(0xFF000000)    // Android TV OLED root canvas & hero fade base
val VelvetCanvas = Color(0xFF08080B)       // --color-canvas (True OLED dark)
val VelvetSurface = Color(0xFF101015)      // --color-surface
val VelvetElevated = Color(0xFF15151B)     // --color-elevated
val VelvetRed = Color(0xFFE50914)          // Playback scrub, active tab underline, brand accent
val VelvetFocusBlue = Color(0xFF3D9BFF)    // Desktop focus ring / 4K badge option
val VelvetAccent = VelvetFocusBlue         // Legacy alias
val VelvetLive = Color(0xFF34D399)         // Positive / Live / Kids badge
val VelvetStar = Color(0xFFFFC857)         // IMDb / TMDB rating badge
val VelvetFg = Color(0xFFFFFFFF)           // Primary text & primary pill CTAs
val VelvetWarmWhite = Color(0xFFF6F5F3)    // Warm white text
val VelvetMuted = Color(0xFFAAA8B2)        // Secondary copy, inactive rail icons
val VelvetFaint = Color(0xFF74727D)        // Captions, hints, metadata

// Frosted glass tokens (M11)
val VelvetPopoverGlass = Color(0x9E0F0F13)  // rgba(15,15,19,0.62)
val VelvetPopoverBorder = Color(0x24FFFFFF) // rgba(255,255,255,0.14)
val VelvetModalGlass = Color(0xD6131317)    // rgba(19,19,23,0.84)
val VelvetModalBorder = Color(0x1FFFFFFF)   // rgba(255,255,255,0.12)
val VelvetSecondaryFill = Color(0x1FFFFFFF) // rgba(255,255,255,0.12)
val VelvetActivePillFill = Color(0x24FFFFFF)// rgba(255,255,255,0.14)

// Legacy glass surface aliases
val VelvetGlassChip = Color(0x12FFFFFF)    // rgba(255,255,255,0.07)
val VelvetGlassBorder = Color(0x17FFFFFF)  // rgba(255,255,255,0.09)
val VelvetGlass = Color(0xB814141B)        // rgba(20,20,27,0.72)
val VelvetGlassStrong = Color(0xE00E0E14)  // rgba(14,14,20,0.88)

// Corner radii tokens (M11)
val CardRadius = 4.dp
val PopoverRadius = 14.dp
val ModalRadius = 18.dp
val PillRadius = 999.dp

// Motion & D-Pad Focus tokens
val VelvetEaseOut = CubicBezierEasing(0.23f, 1f, 0.32f, 1f)
val VelvetGlassEasing = VelvetEaseOut
const val VelvetFocusScale = 1.04f
val VelvetFocusBorderWidth = 2.dp
const val VelvetFocusDurationMs = 150

@OptIn(ExperimentalTvMaterial3Api::class)
private val VelvetColorScheme = darkColorScheme(
    primary = VelvetAccent,
    onPrimary = VelvetCanvas,
    primaryContainer = VelvetElevated,
    onPrimaryContainer = VelvetFg,
    secondary = VelvetLive,
    onSecondary = VelvetCanvas,
    secondaryContainer = VelvetSurface,
    onSecondaryContainer = VelvetFg,
    tertiary = VelvetStar,
    onTertiary = VelvetCanvas,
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
fun VelvetTvTheme(content: @Composable () -> Unit) {
    MaterialTheme(
        colorScheme = VelvetColorScheme,
        typography = VelvetTypography,
        content = content,
    )
}
