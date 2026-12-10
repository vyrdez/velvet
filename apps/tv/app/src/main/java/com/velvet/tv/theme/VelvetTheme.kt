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

// Core OLED design tokens from docs/essentials/DESIGN_SYSTEM.md
val VelvetCanvas = Color(0xFF08080B)       // --color-canvas (True OLED dark)
val VelvetSurface = Color(0xFF101015)      // --color-surface
val VelvetElevated = Color(0xFF15151B)     // --color-elevated
val VelvetFg = Color(0xFFF6F5F3)           // --color-fg
val VelvetMuted = Color(0xFFAAA8B2)        // --color-muted
val VelvetFaint = Color(0xFF74727D)        // --color-faint
val VelvetAccent = Color(0xFF3D9BFF)       // --color-accent (Focus ring, 4K badge, brand dot)
val VelvetStar = Color(0xFFFFC857)         // --color-star (TMDB rating)
val VelvetLive = Color(0xFF34D399)         // Positive / Live (Engine ready, active peers)

// Layered glass surface tokens
val VelvetGlassChip = Color(0x12FFFFFF)    // rgba(255,255,255,0.07)
val VelvetGlassBorder = Color(0x17FFFFFF)  // rgba(255,255,255,0.09)
val VelvetGlass = Color(0xB814141B)        // rgba(20,20,27,0.72)
val VelvetGlassStrong = Color(0xE00E0E14)  // rgba(14,14,20,0.88)

// Motion & D-Pad Focus tokens
val VelvetGlassEasing = CubicBezierEasing(0.25f, 1f, 0.5f, 1f)
const val VelvetFocusScale = 1.035f
val VelvetFocusBorderWidth = 2.dp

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
