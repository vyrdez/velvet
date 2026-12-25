package com.velvet.tv.ui.components

import android.os.Build
import android.view.KeyEvent
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.focusable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsFocusedAsState
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.composed
import androidx.compose.ui.draw.blur
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.rotate
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.tv.material3.ExperimentalTvMaterial3Api
import androidx.tv.material3.Text
import coil.compose.AsyncImage
import com.velvet.tv.theme.CardRadius
import com.velvet.tv.theme.ModalRadius
import com.velvet.tv.theme.PillRadius
import com.velvet.tv.theme.PopoverRadius
import com.velvet.tv.theme.VelvetActivePillFill
import com.velvet.tv.theme.VelvetEaseOut
import com.velvet.tv.theme.VelvetElevated
import com.velvet.tv.theme.VelvetFg
import com.velvet.tv.theme.VelvetFocusBorderWidth
import com.velvet.tv.theme.VelvetFocusDurationMs
import com.velvet.tv.theme.VelvetFocusHalo
import com.velvet.tv.theme.VelvetFocusRing
import com.velvet.tv.theme.VelvetFocusScale
import com.velvet.tv.theme.VelvetHighlightSpring
import com.velvet.tv.theme.VelvetModalBorder
import com.velvet.tv.theme.VelvetModalGlass
import com.velvet.tv.theme.VelvetMuted
import com.velvet.tv.theme.VelvetPopoverBorder
import com.velvet.tv.theme.VelvetPopoverGlass
import com.velvet.tv.theme.VelvetPureBlack
import com.velvet.tv.theme.VelvetSecondaryFill

/**
 * Handles D-pad Center / Enter short tap vs long press (>= 450ms) with zero double trigger.
 */
fun Modifier.tvLongPressClickable(
    longPressMs: Long = 450L,
    onClick: () -> Unit,
    onLongClick: (() -> Unit)? = null,
): Modifier = composed {
    var downAt by remember { mutableLongStateOf(0L) }
    var longPressFired by remember { mutableStateOf(false) }

    this.onPreviewKeyEvent { event ->
        val native = event.nativeKeyEvent
        val isSelect = native.keyCode == KeyEvent.KEYCODE_DPAD_CENTER ||
            native.keyCode == KeyEvent.KEYCODE_ENTER ||
            native.keyCode == KeyEvent.KEYCODE_NUMPAD_ENTER
        if (!isSelect) return@onPreviewKeyEvent false

        when (native.action) {
            KeyEvent.ACTION_DOWN -> {
                if (native.repeatCount == 0) {
                    downAt = native.eventTime
                    longPressFired = false
                } else if (
                    onLongClick != null &&
                    !longPressFired &&
                    (native.eventTime - downAt) >= longPressMs
                ) {
                    longPressFired = true
                    onLongClick()
                }
                true
            }
            KeyEvent.ACTION_UP -> {
                if (!longPressFired) {
                    if (onLongClick != null && downAt > 0L && (native.eventTime - downAt) >= longPressMs) {
                        onLongClick()
                    } else {
                        onClick()
                    }
                }
                downAt = 0L
                longPressFired = false
                true
            }
            else -> false
        }
    }
}

/**
 * Translucent frosted glass backing modifier.
 * Uses real GPU [Modifier.blur] on Android 12+ (API 31+) when applied to a backing layer,
 * with a refined monochrome translucent layered gradient fallback on older APIs.
 */
fun Modifier.velvetGlassBackground(
    cornerRadius: Dp = PopoverRadius,
    alpha: Float = 0.10f,
    blurDp: Dp = 20.dp,
): Modifier {
    val shape = RoundedCornerShape(cornerRadius)
    val clamped = alpha.coerceIn(0.03f, 0.35f)
    val topHighlight = Color.White.copy(alpha = clamped * 1.15f)
    val midFill = Color(0xFF0E0E12).copy(alpha = (0.68f + clamped * 0.45f).coerceAtMost(0.88f))
    val bottomFill = Color(0xFF060608).copy(alpha = (0.76f + clamped * 0.40f).coerceAtMost(0.92f))
    val gradient = Brush.verticalGradient(
        colors = listOf(topHighlight.compositeOverDark(midFill), midFill, bottomFill),
    )
    return this
        .clip(shape)
        .then(
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S && blurDp > 0.dp) {
                Modifier.blur(blurDp)
            } else {
                Modifier
            },
        )
        .background(gradient)
}

private fun Color.compositeOverDark(base: Color): Color {
    val a = this.alpha
    val inv = 1f - a
    return Color(
        red = this.red * a + base.red * inv,
        green = this.green * a + base.green * inv,
        blue = this.blue * a + base.blue * inv,
        alpha = (a + base.alpha * inv).coerceIn(0f, 1f),
    )
}

/**
 * Smooth spring-driven vertical sliding pill highlight (for Settings rows, menus, etc.).
 * Keeps focus gliding fluidly from item to item without blinking out.
 */
@Composable
fun VelvetSlidingPillHighlight(
    targetOffsetY: Dp,
    itemHeight: Dp,
    modifier: Modifier = Modifier,
    cornerRadius: Dp = PillRadius,
    color: Color = VelvetActivePillFill,
    borderColor: Color = Color.Transparent,
) {
    val animatedY by animateDpAsState(
        targetValue = targetOffsetY,
        animationSpec = VelvetHighlightSpring,
        label = "slidingPillY",
    )
    val animatedH by animateDpAsState(
        targetValue = itemHeight,
        animationSpec = VelvetHighlightSpring,
        label = "slidingPillH",
    )
    val shape = RoundedCornerShape(cornerRadius)
    Box(
        modifier = modifier
            .offset(y = animatedY)
            .height(animatedH)
            .clip(shape)
            .background(color)
            .then(
                if (borderColor.alpha > 0f) {
                    Modifier.border(1.dp, borderColor, shape)
                } else {
                    Modifier
                },
            ),
    )
}

/**
 * Smooth spring-driven vertical sliding pill indicator for navigation rail (NO red strip).
 */
@Composable
fun VelvetSlidingRailIndicator(
    targetOffsetY: Dp,
    itemHeight: Dp = 44.dp,
    modifier: Modifier = Modifier,
    isExpanded: Boolean = false,
    cornerRadius: Dp = PillRadius,
    color: Color = VelvetActivePillFill,
) {
    val animatedY by animateDpAsState(
        targetValue = targetOffsetY,
        animationSpec = VelvetHighlightSpring,
        label = "railIndicatorY",
    )
    val animatedH by animateDpAsState(
        targetValue = itemHeight,
        animationSpec = VelvetHighlightSpring,
        label = "railIndicatorH",
    )
    val animatedW by animateDpAsState(
        targetValue = if (isExpanded) 196.dp else 44.dp,
        animationSpec = VelvetHighlightSpring,
        label = "railIndicatorW",
    )
    val shape = RoundedCornerShape(cornerRadius)
    Box(
        modifier = modifier
            .offset(y = animatedY)
            .width(animatedW)
            .height(animatedH)
            .clip(shape)
            .background(color),
    )
}

/**
 * Smooth spring-driven horizontal sliding tab pill (for segmented controls & tab strips).
 */
@Composable
fun VelvetSlidingTabPill(
    targetOffsetX: Dp,
    itemWidth: Dp,
    modifier: Modifier = Modifier,
    height: Dp = 36.dp,
    cornerRadius: Dp = PillRadius,
    color: Color = VelvetActivePillFill,
) {
    val animatedX by animateDpAsState(
        targetValue = targetOffsetX,
        animationSpec = VelvetHighlightSpring,
        label = "slidingTabX",
    )
    val animatedW by animateDpAsState(
        targetValue = itemWidth,
        animationSpec = VelvetHighlightSpring,
        label = "slidingTabW",
    )
    Box(
        modifier = modifier
            .offset(x = animatedX)
            .width(animatedW)
            .height(height)
            .clip(RoundedCornerShape(cornerRadius))
            .background(color),
    )
}

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
fun VelvetPrimaryPill(
    label: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    icon: ImageVector? = null,
    enabled: Boolean = true,
) {
    val interactionSource = remember { MutableInteractionSource() }
    val focused by interactionSource.collectIsFocusedAsState()
    val pressed by interactionSource.collectIsPressedAsState()
    val targetScale = when {
        !enabled -> 1f
        pressed -> 0.97f
        focused -> VelvetFocusScale
        else -> 1f
    }
    val scale by animateFloatAsState(
        targetValue = targetScale,
        animationSpec = tween(VelvetFocusDurationMs, easing = VelvetEaseOut),
        label = "primaryPillScale",
    )
    val shape = RoundedCornerShape(PillRadius)
    Row(
        modifier = modifier
            .graphicsLayer {
                scaleX = scale
                scaleY = scale
            }
            .shadow(
                elevation = if (focused && enabled) 12.dp else 0.dp,
                shape = shape,
                ambientColor = VelvetFocusHalo,
                spotColor = VelvetFocusHalo,
            )
            .clip(shape)
            .background(if (enabled) VelvetFg else VelvetFg.copy(alpha = 0.42f))
            .focusable(enabled = enabled, interactionSource = interactionSource)
            .clickable(enabled = enabled, interactionSource = interactionSource, indication = null, onClick = onClick)
            .padding(horizontal = 22.dp, vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.Center,
    ) {
        if (icon != null) {
            Image(
                imageVector = icon,
                contentDescription = null,
                modifier = Modifier.size(18.dp),
                colorFilter = ColorFilter.tint(VelvetPureBlack),
            )
            Spacer(Modifier.width(8.dp))
        }
        Text(
            text = label,
            color = VelvetPureBlack,
            fontSize = 14.sp,
            fontWeight = FontWeight.SemiBold,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
fun VelvetSecondaryPill(
    label: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    icon: ImageVector? = null,
    active: Boolean = false,
    enabled: Boolean = true,
) {
    val interactionSource = remember { MutableInteractionSource() }
    val focused by interactionSource.collectIsFocusedAsState()
    val pressed by interactionSource.collectIsPressedAsState()
    val targetScale = when {
        !enabled -> 1f
        pressed -> 0.97f
        focused -> VelvetFocusScale
        else -> 1f
    }
    val scale by animateFloatAsState(
        targetValue = targetScale,
        animationSpec = tween(VelvetFocusDurationMs, easing = VelvetEaseOut),
        label = "secondaryPillScale",
    )
    val bg by animateColorAsState(
        targetValue = when {
            focused -> Color(0x33FFFFFF)
            active -> VelvetActivePillFill
            else -> VelvetSecondaryFill
        },
        animationSpec = tween(VelvetFocusDurationMs, easing = VelvetEaseOut),
        label = "secondaryPillBg",
    )
    val shape = RoundedCornerShape(PillRadius)
    Row(
        modifier = modifier
            .graphicsLayer {
                scaleX = scale
                scaleY = scale
            }
            .clip(shape)
            .background(bg)
            .then(
                if (focused) {
                    Modifier.border(1.dp, VelvetFocusRing, shape)
                } else {
                    Modifier
                },
            )
            .focusable(enabled = enabled, interactionSource = interactionSource)
            .clickable(enabled = enabled, interactionSource = interactionSource, indication = null, onClick = onClick)
            .padding(horizontal = 18.dp, vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.Center,
    ) {
        if (icon != null) {
            Image(
                imageVector = icon,
                contentDescription = null,
                modifier = Modifier.size(16.dp),
                colorFilter = ColorFilter.tint(VelvetFg),
            )
            Spacer(Modifier.width(7.dp))
        }
        Text(
            text = label,
            color = if (enabled) VelvetFg else VelvetMuted,
            fontSize = 14.sp,
            fontWeight = FontWeight.Medium,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

@Composable
fun VelvetFrostedPopover(
    modifier: Modifier = Modifier,
    shape: Shape = RoundedCornerShape(PopoverRadius),
    blurDp: Dp = 20.dp,
    content: @Composable BoxScope.() -> Unit,
) {
    Box(
        modifier = modifier
            .clip(shape)
            .border(BorderStroke(1.dp, VelvetPopoverBorder), shape),
    ) {
        // Dedicated backing layer so blur affects the frosted surface without softening foreground text.
        Box(
            modifier = Modifier
                .matchParentSize()
                .velvetGlassBackground(cornerRadius = PopoverRadius, alpha = 0.12f, blurDp = blurDp)
                .background(VelvetPopoverGlass),
        )
        content()
    }
}

@Composable
fun VelvetModalSurface(
    modifier: Modifier = Modifier,
    shape: Shape = RoundedCornerShape(ModalRadius),
    blurDp: Dp = 24.dp,
    content: @Composable BoxScope.() -> Unit,
) {
    Box(
        modifier = modifier
            .clip(shape)
            .border(BorderStroke(1.dp, VelvetModalBorder), shape),
    ) {
        Box(
            modifier = Modifier
                .matchParentSize()
                .velvetGlassBackground(cornerRadius = ModalRadius, alpha = 0.10f, blurDp = blurDp)
                .background(VelvetModalGlass),
        )
        content()
    }
}

@Composable
fun VelvetMediaCard(
    imageUrl: String?,
    title: String,
    width: Dp,
    height: Dp,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    onLongClick: (() -> Unit)? = null,
    overlayContent: @Composable (BoxScope.() -> Unit)? = null,
) {
    val interactionSource = remember { MutableInteractionSource() }
    val focused by interactionSource.collectIsFocusedAsState()
    val pressed by interactionSource.collectIsPressedAsState()
    val targetScale = when {
        pressed -> 0.985f
        focused -> VelvetFocusScale
        else -> 1f
    }
    val scale by animateFloatAsState(
        targetValue = targetScale,
        animationSpec = tween(VelvetFocusDurationMs, easing = VelvetEaseOut),
        label = "mediaCardScale",
    )
    val ringAlpha by animateFloatAsState(
        targetValue = if (focused) 0.60f else 0f,
        animationSpec = tween(VelvetFocusDurationMs, easing = VelvetEaseOut),
        label = "mediaCardRing",
    )
    val shape = RoundedCornerShape(CardRadius)

    Box(
        modifier = modifier
            .width(width)
            .height(height)
            .graphicsLayer {
                scaleX = scale
                scaleY = scale
            }
            .shadow(
                elevation = if (focused) 14.dp else 0.dp,
                shape = shape,
                ambientColor = VelvetFocusHalo,
                spotColor = VelvetFocusHalo,
            )
            .clip(shape)
            .background(VelvetElevated)
            .then(
                if (ringAlpha > 0.01f) {
                    Modifier.border(
                        VelvetFocusBorderWidth,
                        VelvetFg.copy(alpha = ringAlpha),
                        shape,
                    )
                } else {
                    Modifier
                },
            )
            .tvLongPressClickable(onClick = onClick, onLongClick = onLongClick)
            .focusable(interactionSource = interactionSource)
            .clickable(interactionSource = interactionSource, indication = null, onClick = onClick),
    ) {
        if (!imageUrl.isNullOrBlank()) {
            AsyncImage(
                model = imageUrl,
                contentDescription = title,
                contentScale = ContentScale.Crop,
                modifier = Modifier.fillMaxSize(),
            )
        }
        overlayContent?.invoke(this)
    }
}

@Composable
fun VelvetToggle(
    checked: Boolean,
    onToggle: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val interactionSource = remember { MutableInteractionSource() }
    val focused by interactionSource.collectIsFocusedAsState()
    val trackColor by animateColorAsState(
        targetValue = if (checked) VelvetFg else Color(0x2EFFFFFF),
        animationSpec = tween(VelvetFocusDurationMs, easing = VelvetEaseOut),
        label = "toggleTrack",
    )
    val thumbColor = if (checked) VelvetPureBlack else VelvetFg
    val shape = RoundedCornerShape(PillRadius)
    Box(
        modifier = modifier
            .width(44.dp)
            .height(24.dp)
            .clip(shape)
            .background(trackColor)
            .then(
                if (focused) Modifier.border(1.5.dp, VelvetFocusRing, shape) else Modifier,
            )
            .focusable(interactionSource = interactionSource)
            .clickable(interactionSource = interactionSource, indication = null, onClick = onToggle)
            .padding(3.dp),
        contentAlignment = if (checked) Alignment.CenterEnd else Alignment.CenterStart,
    ) {
        Box(
            modifier = Modifier
                .size(18.dp)
                .clip(CircleShape)
                .background(thumbColor),
        )
    }
}

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
fun VelvetSegmentedPill(
    options: List<String>,
    selectedIndex: Int,
    onSelect: (Int) -> Unit,
    modifier: Modifier = Modifier,
) {
    Row(
        modifier = modifier
            .clip(RoundedCornerShape(PillRadius))
            .background(Color(0x14FFFFFF))
            .padding(3.dp),
        horizontalArrangement = Arrangement.spacedBy(2.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        options.forEachIndexed { idx, label ->
            val selected = idx == selectedIndex
            val interactionSource = remember { MutableInteractionSource() }
            val focused by interactionSource.collectIsFocusedAsState()
            val bg by animateColorAsState(
                targetValue = when {
                    selected -> VelvetActivePillFill
                    focused -> Color(0x1AFFFFFF)
                    else -> Color.Transparent
                },
                animationSpec = tween(VelvetFocusDurationMs, easing = VelvetEaseOut),
                label = "segPillBg",
            )
            val shape = RoundedCornerShape(PillRadius)
            Box(
                modifier = Modifier
                    .clip(shape)
                    .background(bg)
                    .then(
                        if (focused) Modifier.border(1.dp, VelvetFocusRing, shape) else Modifier,
                    )
                    .focusable(interactionSource = interactionSource)
                    .clickable(interactionSource = interactionSource, indication = null) { onSelect(idx) }
                    .padding(horizontal = 14.dp, vertical = 6.dp),
            ) {
                Text(
                    text = label,
                    color = if (selected || focused) VelvetFg else VelvetMuted,
                    fontSize = 12.sp,
                    fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Medium,
                    maxLines = 1,
                )
            }
        }
    }
}

/**
 * Sleek desktop-matching tapered monochrome white sweep arc spinner (2.2dp default stroke).
 */
@Composable
fun VelvetArcSpinner(
    modifier: Modifier = Modifier,
    size: Dp = 36.dp,
    strokeWidth: Dp = 2.2.dp,
    color: Color = VelvetFg,
) {
    val transition = rememberInfiniteTransition(label = "arcSpinner")
    val angle by transition.animateFloat(
        initialValue = 0f,
        targetValue = 360f,
        animationSpec = infiniteRepeatable(
            animation = tween(durationMillis = 850, easing = LinearEasing),
            repeatMode = RepeatMode.Restart,
        ),
        label = "arcSpinnerAngle",
    )
    Canvas(modifier = modifier.size(size)) {
        val strokePx = strokeWidth.toPx()
        val sweepBrush = Brush.sweepGradient(
            0.0f to color.copy(alpha = 0f),
            0.35f to color.copy(alpha = 0.08f),
            0.80f to color.copy(alpha = 0.72f),
            1.0f to color,
        )
        rotate(degrees = angle) {
            drawArc(
                brush = sweepBrush,
                startAngle = 0f,
                sweepAngle = 310f,
                useCenter = false,
                style = Stroke(width = strokePx, cap = StrokeCap.Round),
            )
        }
    }
}

@Composable
private fun rememberSkeletonBrush(): Brush {
    val transition = rememberInfiniteTransition(label = "skeletonShimmer")
    val translate by transition.animateFloat(
        initialValue = -320f,
        targetValue = 960f,
        animationSpec = infiniteRepeatable(
            animation = tween(durationMillis = 1250, easing = LinearEasing),
            repeatMode = RepeatMode.Restart,
        ),
        label = "skeletonShimmerX",
    )
    return Brush.linearGradient(
        colors = listOf(
            Color(0xFF0E0E12),
            Color(0xFF1A1A21),
            Color(0xFF0E0E12),
        ),
        start = Offset(translate, 0f),
        end = Offset(translate + 320f, 180f),
    )
}

@Composable
fun VelvetSkeletonBox(
    modifier: Modifier = Modifier,
    cornerRadius: Dp = CardRadius,
) {
    val brush = rememberSkeletonBrush()
    Box(
        modifier = modifier
            .clip(RoundedCornerShape(cornerRadius))
            .background(brush),
    )
}

/**
 * Seamless hero shimmer placeholder shown while Home / Anime / Detail loads.
 */
@Composable
fun VelvetSkeletonHero(
    modifier: Modifier = Modifier,
    height: Dp = 400.dp,
) {
    val brush = rememberSkeletonBrush()
    Box(
        modifier = modifier
            .fillMaxWidth()
            .height(height)
            .background(VelvetPureBlack),
    ) {
        Box(
            modifier = Modifier
                .fillMaxSize()
                .background(brush.let { Brush.verticalGradient(listOf(Color(0xFF0F0F14), VelvetPureBlack)) }),
        )
        Column(
            modifier = Modifier
                .align(Alignment.BottomStart)
                .padding(start = 28.dp, bottom = 36.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Box(
                modifier = Modifier
                    .width(96.dp)
                    .height(14.dp)
                    .clip(RoundedCornerShape(4.dp))
                    .background(brush),
            )
            Box(
                modifier = Modifier
                    .width(340.dp)
                    .height(38.dp)
                    .clip(RoundedCornerShape(6.dp))
                    .background(brush),
            )
            Box(
                modifier = Modifier
                    .width(260.dp)
                    .height(16.dp)
                    .clip(RoundedCornerShape(4.dp))
                    .background(brush),
            )
            Spacer(Modifier.height(4.dp))
            Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                Box(
                    modifier = Modifier
                        .width(116.dp)
                        .height(38.dp)
                        .clip(RoundedCornerShape(PillRadius))
                        .background(brush),
                )
                Box(
                    modifier = Modifier
                        .width(116.dp)
                        .height(38.dp)
                        .clip(RoundedCornerShape(PillRadius))
                        .background(brush),
                )
            }
        }
    }
}

/**
 * Seamless poster row shimmer placeholder shown while rows load.
 */
@Composable
fun VelvetSkeletonRow(
    modifier: Modifier = Modifier,
    cardWidth: Dp = 148.dp,
    cardHeight: Dp = 222.dp,
    count: Int = 7,
    titleWidth: Dp = 140.dp,
) {
    val brush = rememberSkeletonBrush()
    Column(
        modifier = modifier.fillMaxWidth(),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Box(
            modifier = Modifier
                .padding(start = 28.dp)
                .width(titleWidth)
                .height(18.dp)
                .clip(RoundedCornerShape(4.dp))
                .background(brush),
        )
        Row(
            modifier = Modifier.padding(start = 28.dp),
            horizontalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            repeat(count) {
                Box(
                    modifier = Modifier
                        .width(cardWidth)
                        .height(cardHeight)
                        .clip(RoundedCornerShape(CardRadius))
                        .background(brush),
                )
            }
        }
    }
}

/**
 * No-op compatibility stub: bottom-right remote button bar removed across all TV screens.
 */
@Composable
fun VelvetRemoteHintBar(
    hints: List<Pair<String, String>> = emptyList(),
    modifier: Modifier = Modifier,
) {
    // Intentionally empty (M11.1 removes the bottom-right remote hint bar).
}
