package com.velvet.tv.theme

import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.animation.core.SpringSpec
import androidx.compose.animation.core.spring
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.tv.material3.ExperimentalTvMaterial3Api
import androidx.tv.material3.MaterialTheme
import androidx.tv.material3.Typography
import androidx.tv.material3.darkColorScheme

// Pure monochrome OLED cinema tokens (M11.1)
val VelvetPureBlack = Color(0xFF000000)    // Android TV OLED root canvas & hero fade base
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
val VelvetFg = Color(0xFFFFFFFF)           // Primary text & primary pill CTAs
val VelvetWarmWhite = Color(0xFFF6F5F3)    // Warm white text
val VelvetMuted = Color(0xFFB0AEB8)        // Secondary copy, inactive rail icons
val VelvetFaint = Color(0xFF7A7882)        // Captions, hints, metadata

// Translucent layered frosted glass tokens (rgba(255,255,255,0.06..0.14))
val VelvetGlassSubtle = Color(0x0FFFFFFF)   // rgba(255,255,255,0.06)
val VelvetGlassChip = Color(0x14FFFFFF)     // rgba(255,255,255,0.08)
val VelvetGlassBorder = Color(0x1AFFFFFF)   // rgba(255,255,255,0.10)
val VelvetSecondaryFill = Color(0x1AFFFFFF) // rgba(255,255,255,0.10)
val VelvetActivePillFill = Color(0x24FFFFFF)// rgba(255,255,255,0.14)
val VelvetFocusPillFill = Color(0x29FFFFFF) // rgba(255,255,255,0.16)
val VelvetFocusRing = Color(0x99FFFFFF)     // Thin translucent white focus ring
val VelvetFocusHalo = Color(0x47FFFFFF)     // Soft white elevation halo

val VelvetPopoverGlass = Color(0xB80E0E12)  // Translucent dark frosted popover
val VelvetPopoverBorder = Color(0x1FFFFFFF) // rgba(255,255,255,0.12)
val VelvetModalGlass = Color(0xCC101014)    // Translucent dark frosted modal
val VelvetModalBorder = Color(0x1AFFFFFF)   // rgba(255,255,255,0.10)

// Legacy glass surface aliases
val VelvetGlass = Color(0xB8141418)
val VelvetGlassStrong = Color(0xCC0E0E12)

// Corner radii tokens
val CardRadius = 6.dp
val PopoverRadius = 16.dp
val ModalRadius = 20.dp
val PillRadius = 999.dp

// Motion & D-Pad Focus tokens
val VelvetEaseOut = CubicBezierEasing(0.23f, 1f, 0.32f, 1f)
val VelvetGlassEasing = VelvetEaseOut
const val VelvetFocusScale = 1.045f
val VelvetFocusBorderWidth = 1.5.dp
const val VelvetFocusDurationMs = 140
val VelvetHighlightSpring: SpringSpec<Dp> = spring(
    dampingRatio = 0.84f,
    stiffness = 400f,
)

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
fun VelvetTvTheme(content: @Composable () -> Unit) {
    MaterialTheme(
        colorScheme = VelvetColorScheme,
        typography = VelvetTypography,
        content = content,
    )
}
