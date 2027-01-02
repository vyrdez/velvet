package com.velvet.tv.ui.components

import android.os.Build
import android.view.KeyEvent
import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.Crossfade
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.scaleOut
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.focusGroup
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsFocusedAsState
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.Modifier
import androidx.compose.ui.composed
import androidx.compose.ui.draw.blur
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.Shadow
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.rotate
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.LayoutCoordinates
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.tv.material3.ExperimentalTvMaterial3Api
import androidx.tv.material3.Text
import coil.compose.AsyncImage
import com.velvet.tv.theme.ButtonRadius
import com.velvet.tv.theme.CardRadius
import com.velvet.tv.theme.FocusCornerRadius
import com.velvet.tv.theme.LocalVelvetAccentColor
import com.velvet.tv.theme.LocalVelvetReduceMotion
import com.velvet.tv.theme.ModalRadius
import com.velvet.tv.theme.PillRadius
import com.velvet.tv.theme.PopoverRadius
import com.velvet.tv.theme.TvSafeMarginX
import com.velvet.tv.theme.TvSafeMarginY
import com.velvet.tv.theme.VelvetActivePillFill
import com.velvet.tv.theme.VelvetEaseOut
import com.velvet.tv.theme.VelvetElevated
import com.velvet.tv.theme.VelvetFaint
import com.velvet.tv.theme.VelvetFg
import com.velvet.tv.theme.VelvetFocusBorderWidth
import com.velvet.tv.theme.VelvetFocusDurationMs
import com.velvet.tv.theme.VelvetFocusFill
import com.velvet.tv.theme.VelvetFocusFloatSpring
import com.velvet.tv.theme.VelvetFocusHalo
import com.velvet.tv.theme.VelvetFocusRing
import com.velvet.tv.theme.VelvetFocusRingSoft
import com.velvet.tv.theme.VelvetFocusScale
import com.velvet.tv.theme.VelvetHighlightSpring
import com.velvet.tv.theme.VelvetModalBorder
import com.velvet.tv.theme.VelvetModalGlass
import com.velvet.tv.theme.VelvetMuted
import com.velvet.tv.theme.VelvetPopoverBorder
import com.velvet.tv.theme.VelvetPopoverGlass
import com.velvet.tv.theme.VelvetPureBlack
import com.velvet.tv.theme.VelvetSecondaryFill
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlin.math.roundToInt

/**
 * Truncates text strictly on a word boundary so UI copy never cuts mid-word (e.g. "friendsh...").
 */
fun truncateAtWordBoundary(text: String, maxChars: Int): String {
    val cleaned = text.trim().replace(Regex("\\s+"), " ")
    if (cleaned.isEmpty() || maxChars <= 0 || cleaned.length <= maxChars) return cleaned
    if (maxChars <= 3) return cleaned.take(maxChars)

    val limit = (maxChars - 1).coerceAtLeast(1)
    var slice = cleaned.substring(0, limit)
    val nextChar = cleaned[limit]
    if (!nextChar.isWhitespace()) {
        val lastSpace = slice.lastIndexOf(' ')
        if (lastSpace > 0) {
            slice = slice.substring(0, lastSpace)
        }
    }
    val trimmed = slice.trimEnd(' ', ',', ';', ':', '-', '—', '.', '!', '?')
    return if (trimmed.isEmpty()) "${cleaned.take(limit).trimEnd()}…" else "$trimmed…"
}

/**
 * Tracks active screen-level modals (e.g. [VelvetTvPickerModal]) so [MainActivity] can
 * automatically block background rail/navigation focus while any modal is open.
 */
class VelvetModalFocusState {
    private var activeCount by mutableIntStateOf(0)

    val hasActiveModal: Boolean
        get() = activeCount > 0

    fun acquire() {
        activeCount++
    }

    fun release() {
        activeCount = (activeCount - 1).coerceAtLeast(0)
    }
}

val LocalVelvetModalFocusState = compositionLocalOf<VelvetModalFocusState?> { null }

/**
 * Tracks the active screen's primary D-pad focus target so host overlays (e.g. ExpandedNavSidebar)
 * can deterministically restore focus when closed even if focusRestorer() has no saved target.
 */
class VelvetPrimaryFocusRegistry {
    private val requesters = mutableListOf<FocusRequester>()

    fun register(requester: FocusRequester) {
        requesters.remove(requester)
        requesters.add(requester)
    }

    fun unregister(requester: FocusRequester) {
        requesters.remove(requester)
    }

    fun requestPrimaryFocus(): Boolean {
        for (i in requesters.lastIndex downTo 0) {
            if (runCatching { requesters[i].requestFocus() }.isSuccess) {
                return true
            }
        }
        return false
    }
}

val LocalVelvetPrimaryFocusRegistry = compositionLocalOf<VelvetPrimaryFocusRegistry?> { null }

/**
 * Registers [requester] as the current screen's primary focus target for sidebar close recovery.
 */
@Composable
fun RegisterPrimaryContentFocus(requester: FocusRequester) {
    val registry = LocalVelvetPrimaryFocusRegistry.current
    DisposableEffect(registry, requester) {
        registry?.register(requester)
        onDispose { registry?.unregister(requester) }
    }
}

/**
 * Lazily resolves official TMDB title logo URLs (`bridge::getMediaLogoUrl`) for cards & heroes
 * without threading [com.velvet.tv.data.VelvetCoreBridge] through every composable.
 */
val LocalVelvetLogoLoader = compositionLocalOf<(suspend (mediaType: String, id: Long) -> String?)?> { null }

/**
 * Registers an in-screen overlay/modal with the root host while [visible] is true so
 * background navigation rail focus is strictly isolated.
 */
@Composable
fun VelvetRegisterModalOverlay(visible: Boolean) {
    val hostState = LocalVelvetModalFocusState.current
    DisposableEffect(visible, hostState) {
        if (visible && hostState != null) {
            hostState.acquire()
            onDispose { hostState.release() }
        } else {
            onDispose { }
        }
    }
}

/**
 * Strictly blocks D-pad focus from entering or remaining inside a background subtree while
 * a foreground modal, drawer, or picker is open.
 */
@OptIn(ExperimentalComposeUiApi::class)
fun Modifier.velvetBlockFocusWhen(blocked: Boolean): Modifier =
    this.focusProperties {
        if (blocked) {
            canFocus = false
            enter = { FocusRequester.Cancel }
        }
    }

/**
 * Handles D-pad Center / Enter short tap vs long press (>= 450ms) with zero double trigger.
 */
fun Modifier.tvLongPressClickable(
    longPressMs: Long = 450L,
    onClick: () -> Unit,
    onLongClick: (() -> Unit)? = null,
    onPressStateChange: ((Boolean) -> Unit)? = null,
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
                    onPressStateChange?.invoke(true)
                } else if (
                    onLongClick != null &&
                    !longPressFired &&
                    (native.eventTime - downAt) >= longPressMs
                ) {
                    longPressFired = true
                    onPressStateChange?.invoke(false)
                    onLongClick()
                }
                true
            }
            KeyEvent.ACTION_UP -> {
                onPressStateChange?.invoke(false)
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
 * Scope for children inside [VelvetGlidingFocusBox] to register as gliding focus targets.
 */
interface VelvetGlidingFocusScope {
    fun Modifier.glidingFocusTarget(key: Any? = null): Modifier
}

private class VelvetGlidingFocusState : VelvetGlidingFocusScope {
    var containerCoords: LayoutCoordinates? = null
    var activeKey by mutableStateOf<Any?>(null)
    var activeRect by mutableStateOf<Rect?>(null)
    var hasFocus by mutableStateOf(false)

    private fun reportBounds(key: Any, coords: LayoutCoordinates?) {
        val parent = containerCoords ?: return
        val child = coords ?: return
        if (!parent.isAttached || !child.isAttached) return
        val rect = runCatching { parent.localBoundingBoxOf(child, clipBounds = false) }.getOrNull() ?: return
        if (rect.width > 0f && rect.height > 0f) {
            activeRect = rect
            activeKey = key
            hasFocus = true
        }
    }

    override fun Modifier.glidingFocusTarget(key: Any?): Modifier = composed {
        val stableKey = remember(key) { key ?: Any() }
        var itemCoords by remember { mutableStateOf<LayoutCoordinates?>(null) }
        var itemFocused by remember { mutableStateOf(false) }

        this
            .onGloballyPositioned { coords ->
                itemCoords = coords
                if (itemFocused) {
                    reportBounds(stableKey, coords)
                }
            }
            .onFocusChanged { focusState ->
                itemFocused = focusState.isFocused
                if (focusState.isFocused) {
                    reportBounds(stableKey, itemCoords)
                } else if (activeKey == stableKey) {
                    hasFocus = false
                }
            }
    }
}

/**
 * Draw-phase gliding focus container.
 * Animates a single sleek ~9dp rounded translucent white highlight + white border smoothly
 * across focused child targets in X/Y/width/height/alpha via [VelvetFocusFloatSpring]
 * without layout recomposition or blinking out between adjacent targets.
 */
@Composable
fun VelvetGlidingFocusBox(
    modifier: Modifier = Modifier,
    cornerRadius: Dp = FocusCornerRadius,
    fillColor: Color = VelvetFocusFill,
    borderColor: Color = VelvetFocusRing,
    borderWidth: Dp = VelvetFocusBorderWidth,
    content: @Composable VelvetGlidingFocusScope.() -> Unit,
) {
    val state = remember { VelvetGlidingFocusState() }
    val accent = LocalVelvetAccentColor.current
    val reduceMotion = LocalVelvetReduceMotion.current
    val effectiveBorderColor = if (borderColor == VelvetFocusRing && accent != VelvetFg) {
        accent.copy(alpha = 0.90f)
    } else {
        borderColor
    }
    val animX = remember { Animatable(0f) }
    val animY = remember { Animatable(0f) }
    val animW = remember { Animatable(0f) }
    val animH = remember { Animatable(0f) }
    var initialized by remember { mutableStateOf(false) }

    val targetAlpha = if (state.hasFocus && state.activeRect != null) 1f else 0f
    val animAlpha by animateFloatAsState(
        targetValue = targetAlpha,
        animationSpec = tween(durationMillis = if (reduceMotion) 0 else VelvetFocusDurationMs, easing = VelvetEaseOut),
        label = "glidingFocusAlpha",
    )

    LaunchedEffect(state.activeRect, reduceMotion) {
        val rect = state.activeRect ?: return@LaunchedEffect
        if (!initialized || reduceMotion) {
            initialized = true
            animX.snapTo(rect.left)
            animY.snapTo(rect.top)
            animW.snapTo(rect.width)
            animH.snapTo(rect.height)
        } else {
            launch { animX.animateTo(rect.left, VelvetFocusFloatSpring) }
            launch { animY.animateTo(rect.top, VelvetFocusFloatSpring) }
            launch { animW.animateTo(rect.width, VelvetFocusFloatSpring) }
            launch { animH.animateTo(rect.height, VelvetFocusFloatSpring) }
        }
    }

    Box(
        modifier = modifier
            .onGloballyPositioned { coords -> state.containerCoords = coords }
            .drawWithContent {
                val a = animAlpha
                val w = animW.value
                val h = animH.value
                val radiusPx = cornerRadius.toPx()
                val topLeft = Offset(animX.value, animY.value)
                val boxSize = Size(w, h)
                if (a > 0.01f && w > 1f && h > 1f && fillColor.alpha > 0f) {
                    drawRoundRect(
                        color = fillColor.copy(alpha = fillColor.alpha * a),
                        topLeft = topLeft,
                        size = boxSize,
                        cornerRadius = CornerRadius(radiusPx, radiusPx),
                    )
                }
                drawContent()
                if (a > 0.01f && w > 1f && h > 1f && effectiveBorderColor.alpha > 0f && borderWidth > 0.dp) {
                    val strokePx = borderWidth.toPx()
                    drawRoundRect(
                        color = effectiveBorderColor.copy(alpha = effectiveBorderColor.alpha * a),
                        topLeft = Offset(topLeft.x + strokePx / 2f, topLeft.y + strokePx / 2f),
                        size = Size((w - strokePx).coerceAtLeast(0f), (h - strokePx).coerceAtLeast(0f)),
                        cornerRadius = CornerRadius(radiusPx, radiusPx),
                        style = Stroke(width = strokePx),
                    )
                }
            },
    ) {
        state.content()
    }
}

/**
 * Smooth spring-driven vertical gliding highlight (for Settings rows, sidebar items, popovers).
 * Uses modern 9dp rounded corners + subtle white border and alpha interpolation.
 */
@Composable
fun VelvetSlidingPillHighlight(
    targetOffsetY: Dp,
    itemHeight: Dp,
    modifier: Modifier = Modifier,
    cornerRadius: Dp = FocusCornerRadius,
    color: Color = VelvetActivePillFill,
    borderColor: Color = VelvetFocusRingSoft,
    visible: Boolean = true,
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
    val animatedAlpha by animateFloatAsState(
        targetValue = if (visible) 1f else 0f,
        animationSpec = tween(VelvetFocusDurationMs, easing = VelvetEaseOut),
        label = "slidingPillAlpha",
    )
    val shape = RoundedCornerShape(cornerRadius)
    Box(
        modifier = modifier
            .offset { IntOffset(0, animatedY.roundToPx()) }
            .height(animatedH)
            .graphicsLayer { alpha = animatedAlpha }
            .clip(shape)
            .background(color)
            .then(
                if (borderColor.alpha > 0f) {
                    Modifier.border(1.25.dp, borderColor, shape)
                } else {
                    Modifier
                },
            ),
    )
}

/**
 * Smooth spring-driven vertical gliding indicator for the persistent navigation rail (NO red strip).
 */
@Composable
fun VelvetSlidingRailIndicator(
    targetOffsetY: Dp,
    itemHeight: Dp = 42.dp,
    modifier: Modifier = Modifier,
    isExpanded: Boolean = false,
    cornerRadius: Dp = FocusCornerRadius,
    color: Color = VelvetActivePillFill,
    borderColor: Color = VelvetFocusRingSoft,
    alpha: Float = 1f,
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
    val animatedAlpha by animateFloatAsState(
        targetValue = alpha.coerceIn(0f, 1f),
        animationSpec = tween(VelvetFocusDurationMs, easing = VelvetEaseOut),
        label = "railIndicatorAlpha",
    )
    val shape = RoundedCornerShape(cornerRadius)
    Box(
        modifier = modifier
            .offset { IntOffset(0, animatedY.roundToPx()) }
            .width(animatedW)
            .height(animatedH)
            .graphicsLayer { this.alpha = animatedAlpha }
            .clip(shape)
            .background(color)
            .then(
                if (borderColor.alpha > 0f) {
                    Modifier.border(1.25.dp, borderColor, shape)
                } else {
                    Modifier
                },
            ),
    )
}

/**
 * Smooth spring-driven horizontal gliding tab highlight (for segmented controls & tab strips).
 */
@Composable
fun VelvetSlidingTabPill(
    targetOffsetX: Dp,
    itemWidth: Dp,
    modifier: Modifier = Modifier,
    height: Dp = 36.dp,
    cornerRadius: Dp = FocusCornerRadius,
    color: Color = VelvetActivePillFill,
    borderColor: Color = VelvetFocusRingSoft,
    alpha: Float = 1f,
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
    val animatedAlpha by animateFloatAsState(
        targetValue = alpha.coerceIn(0f, 1f),
        animationSpec = tween(VelvetFocusDurationMs, easing = VelvetEaseOut),
        label = "slidingTabAlpha",
    )
    val shape = RoundedCornerShape(cornerRadius)
    Box(
        modifier = modifier
            .offset { IntOffset(animatedX.roundToPx(), 0) }
            .width(animatedW)
            .height(height)
            .graphicsLayer { this.alpha = animatedAlpha }
            .clip(shape)
            .background(color)
            .then(
                if (borderColor.alpha > 0f) {
                    Modifier.border(1.25.dp, borderColor, shape)
                } else {
                    Modifier
                },
            ),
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
    val accent = LocalVelvetAccentColor.current
    val reduceMotion = LocalVelvetReduceMotion.current
    val animMs = if (reduceMotion) 0 else VelvetFocusDurationMs
    val interactionSource = remember { MutableInteractionSource() }
    val focused by interactionSource.collectIsFocusedAsState()
    val pressed by interactionSource.collectIsPressedAsState()
    val targetScale = when {
        !enabled -> 1f
        pressed -> 0.97f
        focused -> 1.05f
        else -> 1f
    }
    val scale by animateFloatAsState(
        targetValue = targetScale,
        animationSpec = tween(animMs, easing = VelvetEaseOut),
        label = "primaryPillScale",
    )
    val fillColor = if (accent != VelvetFg) accent else VelvetFg
    val onFillColor = if ((0.299f * fillColor.red + 0.587f * fillColor.green + 0.114f * fillColor.blue) > 0.52f) {
        VelvetPureBlack
    } else {
        VelvetFg
    }
    val outerShape = RoundedCornerShape(ButtonRadius + 3.dp)
    val innerShape = RoundedCornerShape(ButtonRadius)
    Row(
        modifier = modifier
            .graphicsLayer {
                scaleX = scale
                scaleY = scale
            }
            .shadow(
                elevation = if (focused && enabled) 16.dp else 0.dp,
                shape = outerShape,
                ambientColor = if (accent != VelvetFg) accent.copy(alpha = 0.40f) else VelvetFocusHalo,
                spotColor = if (accent != VelvetFg) accent.copy(alpha = 0.40f) else VelvetFocusHalo,
            )
            .then(
                if (focused && enabled) {
                    Modifier.border(2.dp, fillColor, outerShape)
                } else {
                    Modifier
                },
            )
            .padding(3.dp)
            .clip(innerShape)
            .background(if (enabled) fillColor else fillColor.copy(alpha = 0.42f))
            .clickable(enabled = enabled, interactionSource = interactionSource, indication = null, onClick = onClick)
            .padding(horizontal = 20.dp, vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.Center,
    ) {
        if (icon != null) {
            Image(
                imageVector = icon,
                contentDescription = null,
                modifier = Modifier.size(17.dp),
                colorFilter = ColorFilter.tint(onFillColor),
            )
            Spacer(Modifier.width(7.dp))
        }
        Text(
            text = label,
            color = onFillColor,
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
    val accent = LocalVelvetAccentColor.current
    val reduceMotion = LocalVelvetReduceMotion.current
    val animMs = if (reduceMotion) 0 else VelvetFocusDurationMs
    val ringColor = if (accent != VelvetFg) accent.copy(alpha = 0.90f) else VelvetFocusRing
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
        animationSpec = tween(animMs, easing = VelvetEaseOut),
        label = "secondaryPillScale",
    )
    val bg by animateColorAsState(
        targetValue = when {
            focused -> Color(0x33FFFFFF)
            active -> VelvetActivePillFill
            else -> VelvetSecondaryFill
        },
        animationSpec = tween(animMs, easing = VelvetEaseOut),
        label = "secondaryPillBg",
    )
    val shape = RoundedCornerShape(ButtonRadius)
    Row(
        modifier = modifier
            .graphicsLayer {
                scaleX = scale
                scaleY = scale
            }
            .clip(shape)
            .background(bg)
            .then(
                if (focused && enabled) {
                    Modifier.border(VelvetFocusBorderWidth, ringColor, shape)
                } else {
                    Modifier
                },
            )
            .clickable(enabled = enabled, interactionSource = interactionSource, indication = null, onClick = onClick)
            .padding(horizontal = 16.dp, vertical = 10.dp),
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

/**
 * Reusable option entry for [VelvetTvPickerModal].
 */
data class VelvetPickerOption<T>(
    val value: T,
    val label: String,
    val subtitle: String? = null,
    val swatchColor: Color? = null,
)

/**
 * Reusable translucent blurred-glass TV selector overlay for Settings, Anime filters, and
 * Detail Season selection.
 *
 * Guarantees strict focus isolation:
 * - Registers with [LocalVelvetModalFocusState] so root rail focus is blocked while open.
 * - Traps D-pad directional exits inside the modal list while [visible] is true.
 * - Handles Back / Backspace / Escape cleanly and optionally restores focus to [restoreFocusRequester].
 */
@OptIn(ExperimentalTvMaterial3Api::class, ExperimentalComposeUiApi::class)
@Composable
fun <T> VelvetTvPickerModal(
    visible: Boolean,
    title: String,
    options: List<VelvetPickerOption<T>>,
    selectedValue: T?,
    onSelect: (T) -> Unit,
    onDismiss: () -> Unit,
    modifier: Modifier = Modifier,
    subtitle: String? = null,
    multiSelectedValues: Set<T>? = null,
    closeOnSelect: Boolean = true,
    restoreFocusRequester: FocusRequester? = null,
) {
    VelvetRegisterModalOverlay(visible)
    BackHandler(enabled = visible) { onDismiss() }

    val listState = rememberLazyListState()
    val initialItemFocus = remember { FocusRequester() }
    var wasVisible by remember { mutableStateOf(false) }
    var cachedRestoreRequester by remember { mutableStateOf<FocusRequester?>(null) }

    if (visible && restoreFocusRequester != null) {
        cachedRestoreRequester = restoreFocusRequester
    }

    val selectedIndex = remember(options, selectedValue, multiSelectedValues) {
        val idx = when {
            selectedValue != null -> options.indexOfFirst { it.value == selectedValue }
            !multiSelectedValues.isNullOrEmpty() -> options.indexOfFirst { it.value in multiSelectedValues }
            else -> 0
        }
        idx.coerceAtLeast(0)
    }

    LaunchedEffect(visible) {
        if (visible) {
            wasVisible = true
            withFrameNanos { }
            if (options.isNotEmpty()) {
                runCatching { listState.scrollToItem((selectedIndex - 2).coerceAtLeast(0)) }
            }
            repeat(6) {
                withFrameNanos { }
                if (runCatching { initialItemFocus.requestFocus() }.isSuccess) {
                    return@LaunchedEffect
                }
            }
        } else if (wasVisible) {
            wasVisible = false
            val target = restoreFocusRequester ?: cachedRestoreRequester
            cachedRestoreRequester = null
            if (target != null) {
                // Wait 2 frames so parent velvetBlockFocusWhen(false) clears before restoring focus.
                withFrameNanos { }
                withFrameNanos { }
                runCatching { target.requestFocus() }
            }
        }
    }

    AnimatedVisibility(
        visible = visible,
        enter = fadeIn(tween(160, easing = VelvetEaseOut)) +
            scaleIn(initialScale = 0.96f, animationSpec = tween(180, easing = VelvetEaseOut)),
        exit = fadeOut(tween(120)) + scaleOut(targetScale = 0.97f, animationSpec = tween(120)),
        modifier = modifier.fillMaxSize(),
    ) {
        Box(
            contentAlignment = Alignment.Center,
            modifier = Modifier
                .fillMaxSize()
                .background(Color(0xB8000000))
                .onPreviewKeyEvent { event ->
                    val native = event.nativeKeyEvent
                    if (native.action != KeyEvent.ACTION_DOWN) return@onPreviewKeyEvent false
                    when (native.keyCode) {
                        KeyEvent.KEYCODE_DEL,
                        KeyEvent.KEYCODE_ESCAPE,
                        -> {
                            onDismiss()
                            true
                        }
                        KeyEvent.KEYCODE_DPAD_LEFT,
                        KeyEvent.KEYCODE_DPAD_RIGHT,
                        -> true
                        else -> false
                    }
                }
                .pointerInput(Unit) {
                    detectTapGestures { onDismiss() }
                },
        ) {
            VelvetModalSurface(
                modifier = Modifier
                    .width(400.dp)
                    .heightIn(max = 420.dp)
                    .padding(horizontal = TvSafeMarginX, vertical = TvSafeMarginY)
                    .focusGroup()
                    .focusProperties {
                        if (visible) {
                            exit = { FocusRequester.Cancel }
                        }
                    }
                    .pointerInput(Unit) {
                        detectTapGestures { }
                    },
            ) {
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 18.dp, vertical = 16.dp),
                ) {
                    Text(
                        text = title,
                        color = VelvetFg,
                        fontSize = 18.sp,
                        fontWeight = FontWeight.SemiBold,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                    if (!subtitle.isNullOrBlank()) {
                        Spacer(Modifier.height(4.dp))
                        Text(
                            text = subtitle,
                            color = VelvetMuted,
                            fontSize = 12.sp,
                            maxLines = 2,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                    Spacer(Modifier.height(12.dp))

                    VelvetGlidingFocusBox(
                        cornerRadius = FocusCornerRadius,
                        fillColor = VelvetFocusFill,
                        borderColor = VelvetFocusRing,
                        modifier = Modifier
                            .fillMaxWidth()
                            .clipToBounds(),
                    ) {
                        LazyColumn(
                            state = listState,
                            verticalArrangement = Arrangement.spacedBy(4.dp),
                            contentPadding = PaddingValues(vertical = 2.dp),
                            modifier = Modifier
                                .fillMaxWidth()
                                .heightIn(max = 320.dp),
                        ) {
                            itemsIndexed(
                                items = options,
                                key = { idx, opt -> "${idx}_${opt.label}" },
                            ) { idx, option ->
                                val isSelected = if (multiSelectedValues != null) {
                                    option.value in multiSelectedValues
                                } else {
                                    option.value == selectedValue
                                }
                                val rowInteraction = remember { MutableInteractionSource() }
                                val focused by rowInteraction.collectIsFocusedAsState()
                                val itemModifier = Modifier
                                    .fillMaxWidth()
                                    .focusProperties {
                                        if (idx == 0) up = FocusRequester.Cancel
                                        if (idx == options.lastIndex) down = FocusRequester.Cancel
                                    }
                                    .glidingFocusTarget(key = idx)
                                    .then(
                                        if (idx == selectedIndex) {
                                            Modifier.focusRequester(initialItemFocus)
                                        } else {
                                            Modifier
                                        },
                                    )
                                    .clip(RoundedCornerShape(FocusCornerRadius))
                                    .background(if (isSelected && !focused) VelvetActivePillFill else Color.Transparent)
                                    .clickable(
                                        interactionSource = rowInteraction,
                                        indication = null,
                                    ) {
                                        onSelect(option.value)
                                        if (closeOnSelect) {
                                            onDismiss()
                                        }
                                    }
                                    .padding(horizontal = 14.dp, vertical = 10.dp)

                                Row(
                                    verticalAlignment = Alignment.CenterVertically,
                                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                                    modifier = itemModifier,
                                ) {
                                    if (option.swatchColor != null) {
                                        Box(
                                            modifier = Modifier
                                                .size(16.dp)
                                                .clip(CircleShape)
                                                .background(option.swatchColor)
                                                .border(1.dp, Color(0x4DFFFFFF), CircleShape),
                                        )
                                    }
                                    Column(modifier = Modifier.weight(1f)) {
                                        Text(
                                            text = option.label,
                                            color = if (focused || isSelected) VelvetFg else VelvetMuted,
                                            fontSize = 14.sp,
                                            fontWeight = if (isSelected || focused) FontWeight.SemiBold else FontWeight.Medium,
                                            maxLines = 1,
                                            overflow = TextOverflow.Ellipsis,
                                        )
                                        if (!option.subtitle.isNullOrBlank()) {
                                            Text(
                                                text = option.subtitle,
                                                color = VelvetFaint,
                                                fontSize = 11.sp,
                                                maxLines = 1,
                                                overflow = TextOverflow.Ellipsis,
                                            )
                                        }
                                    }
                                    if (isSelected) {
                                        Image(
                                            imageVector = VelvetIcons.Check,
                                            contentDescription = "Selected",
                                            modifier = Modifier.size(18.dp),
                                            colorFilter = ColorFilter.tint(VelvetFg),
                                        )
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
fun VelvetPickerTriggerPill(
    prefix: String,
    value: String,
    isExpanded: Boolean,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    active: Boolean = false,
) {
    val reduceMotion = LocalVelvetReduceMotion.current
    val animMs = if (reduceMotion) 0 else 140
    val chevronMs = if (reduceMotion) 0 else 160
    val interaction = remember { MutableInteractionSource() }
    val focused by interaction.collectIsFocusedAsState()
    val pressed by interaction.collectIsPressedAsState()
    var pressedSelectDown by remember { mutableStateOf(false) }
    val shape = RoundedCornerShape(FocusCornerRadius)

    val targetScale = when {
        pressed || pressedSelectDown -> 0.97f
        focused -> 1.04f
        else -> 1f
    }
    val scale by animateFloatAsState(
        targetValue = targetScale,
        animationSpec = tween(animMs, easing = VelvetEaseOut),
        label = "pickerTriggerScale",
    )
    val fillColor by animateColorAsState(
        targetValue = when {
            focused -> VelvetFg
            active || isExpanded -> VelvetActivePillFill
            else -> Color(0x3A000000)
        },
        animationSpec = tween(animMs, easing = VelvetEaseOut),
        label = "pickerTriggerFill",
    )
    val borderColor by animateColorAsState(
        targetValue = when {
            focused -> VelvetFg
            active || isExpanded -> VelvetFocusRing
            else -> Color(0x28FFFFFF)
        },
        animationSpec = tween(animMs, easing = VelvetEaseOut),
        label = "pickerTriggerBorder",
    )
    val prefixColor by animateColorAsState(
        targetValue = if (focused) VelvetPureBlack.copy(alpha = 0.68f) else VelvetMuted,
        animationSpec = tween(animMs, easing = VelvetEaseOut),
        label = "pickerTriggerPrefix",
    )
    val valueColor by animateColorAsState(
        targetValue = if (focused) VelvetPureBlack else VelvetFg,
        animationSpec = tween(animMs, easing = VelvetEaseOut),
        label = "pickerTriggerValue",
    )
    val chevronRotation by animateFloatAsState(
        targetValue = if (isExpanded) 180f else 0f,
        animationSpec = tween(chevronMs, easing = VelvetEaseOut),
        label = "pickerTriggerChevron",
    )

    Row(
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(5.dp),
        modifier = modifier
            .height(34.dp)
            .graphicsLayer {
                scaleX = scale
                scaleY = scale
            }
            .onFocusChanged {
                if (!it.isFocused) pressedSelectDown = false
            }
            .clip(shape)
            .background(fillColor)
            .border(
                width = if (focused) VelvetFocusBorderWidth else 1.dp,
                color = borderColor,
                shape = shape,
            )
            // Fire on ACTION_UP after matching ACTION_DOWN so releasing OK never leaks into the opened modal.
            .onPreviewKeyEvent { event ->
                val native = event.nativeKeyEvent
                val isSelect = native.keyCode == KeyEvent.KEYCODE_DPAD_CENTER ||
                    native.keyCode == KeyEvent.KEYCODE_ENTER ||
                    native.keyCode == KeyEvent.KEYCODE_NUMPAD_ENTER
                if (!isSelect) return@onPreviewKeyEvent false
                when (native.action) {
                    KeyEvent.ACTION_DOWN -> {
                        if (native.repeatCount == 0) {
                            pressedSelectDown = true
                        }
                        true
                    }
                    KeyEvent.ACTION_UP -> {
                        if (pressedSelectDown) {
                            pressedSelectDown = false
                            onClick()
                        }
                        true
                    }
                    else -> false
                }
            }
            .clickable(interactionSource = interaction, indication = null, onClick = onClick)
            .padding(horizontal = 12.dp),
    ) {
        Text(
            text = prefix,
            color = prefixColor,
            fontSize = 12.sp,
            fontWeight = FontWeight.Normal,
            maxLines = 1,
        )
        Text(
            text = value,
            color = valueColor,
            fontSize = 12.sp,
            fontWeight = FontWeight.SemiBold,
            maxLines = 1,
        )
        Image(
            imageVector = VelvetIcons.ChevronDown,
            contentDescription = null,
            modifier = Modifier
                .size(13.dp)
                .graphicsLayer { rotationZ = chevronRotation },
            colorFilter = ColorFilter.tint(valueColor),
        )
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
    showBottomScrim: Boolean = true,
    mediaType: String? = null,
    mediaId: Long? = null,
    logoUrl: String? = null,
    showTitleOverlay: Boolean = false,
    overlayContent: @Composable (BoxScope.() -> Unit)? = null,
) {
    val accent = LocalVelvetAccentColor.current
    val reduceMotion = LocalVelvetReduceMotion.current
    val animMs = if (reduceMotion) 0 else VelvetFocusDurationMs
    val logoLoader = LocalVelvetLogoLoader.current
    val autoLogoEnabled = showTitleOverlay || !logoUrl.isNullOrBlank() || (!mediaType.isNullOrBlank() && mediaId != null && mediaId > 0L)
    val directLogo = logoUrl?.takeIf { it.isNotBlank() }
    var resolvedLogoUrl by remember(mediaType, mediaId, directLogo) {
        mutableStateOf(directLogo)
    }
    var logoResolved by remember(mediaType, mediaId, directLogo, logoLoader, autoLogoEnabled) {
        mutableStateOf(!autoLogoEnabled || directLogo != null || logoLoader == null || mediaType.isNullOrBlank() || mediaId == null || mediaId <= 0L)
    }
    var logoFailed by remember(mediaType, mediaId, directLogo) { mutableStateOf(false) }

    LaunchedEffect(mediaType, mediaId, directLogo, logoLoader, autoLogoEnabled) {
        if (!autoLogoEnabled) return@LaunchedEffect
        if (directLogo != null) {
            resolvedLogoUrl = directLogo
            logoFailed = false
            logoResolved = true
            return@LaunchedEffect
        }
        if (logoLoader != null && !mediaType.isNullOrBlank() && mediaId != null && mediaId > 0L) {
            var fetched = runCatching { logoLoader(mediaType, mediaId) }.getOrNull()
                ?.takeIf { it.isNotBlank() }
            if (fetched == null) {
                // Retry once after a brief delay to recover from transient 429/network blips.
                delay(450L)
                fetched = runCatching { logoLoader(mediaType, mediaId) }.getOrNull()
                    ?.takeIf { it.isNotBlank() }
            }
            if (fetched != null) {
                resolvedLogoUrl = fetched
                logoFailed = false
            }
            logoResolved = true
        } else {
            logoResolved = true
        }
    }

    val interactionSource = remember { MutableInteractionSource() }
    val focused by interactionSource.collectIsFocusedAsState()
    val pressed by interactionSource.collectIsPressedAsState()
    var selectDown by remember { mutableStateOf(false) }
    val targetScale = when {
        pressed || selectDown -> 0.97f
        focused -> VelvetFocusScale
        else -> 1f
    }
    val scale by animateFloatAsState(
        targetValue = targetScale,
        animationSpec = tween(animMs, easing = VelvetEaseOut),
        label = "mediaCardScale",
    )
    val ringAlpha by animateFloatAsState(
        targetValue = if (focused) 0.94f else 0f,
        animationSpec = tween(animMs, easing = VelvetEaseOut),
        label = "mediaCardRing",
    )
    val focusShadowColor = if (accent != VelvetFg) accent.copy(alpha = 0.36f) else VelvetFocusHalo
    val focusRingColor = if (accent != VelvetFg) accent else VelvetFg
    val shape = RoundedCornerShape(CardRadius)
    val overlayState = when {
        !autoLogoEnabled -> 0
        !resolvedLogoUrl.isNullOrBlank() && !logoFailed -> 2
        logoResolved -> 1
        else -> 0
    }
    val fallbackTitle = remember(title) { truncateAtWordBoundary(title, 32) }

    Box(
        modifier = modifier
            .width(width)
            .height(height)
            .graphicsLayer {
                scaleX = scale
                scaleY = scale
            }
            .shadow(
                elevation = if (focused) 16.dp else 0.dp,
                shape = shape,
                ambientColor = focusShadowColor,
                spotColor = focusShadowColor,
            )
            .clip(shape)
            .background(VelvetElevated)
            .onFocusChanged { if (!it.isFocused) selectDown = false }
            .tvLongPressClickable(
                onClick = onClick,
                onLongClick = onLongClick,
                onPressStateChange = { selectDown = it },
            )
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
        // Subtle dark bottom scrim keeps title logos & fallback text crisp over bright artwork.
        if (showBottomScrim || autoLogoEnabled) {
            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .height(height * 0.54f)
                    .align(Alignment.BottomCenter)
                    .background(
                        Brush.verticalGradient(
                            colorStops = arrayOf(
                                0.0f to Color.Transparent,
                                0.45f to Color(0x6B000000),
                                1.0f to Color(0xE0000000),
                            ),
                        ),
                    ),
            )
        }
        if (autoLogoEnabled) {
            Crossfade(
                targetState = overlayState,
                animationSpec = tween(durationMillis = if (reduceMotion) 0 else 220, easing = VelvetEaseOut),
                modifier = Modifier.align(Alignment.BottomStart),
                label = "mediaCardLogoCrossfade",
            ) { state ->
                when (state) {
                    2 -> AsyncImage(
                        model = resolvedLogoUrl,
                        contentDescription = title,
                        contentScale = ContentScale.Fit,
                        alignment = Alignment.BottomStart,
                        onError = { logoFailed = true },
                        modifier = Modifier
                            .padding(horizontal = 10.dp, vertical = 9.dp)
                            .widthIn(max = width * 0.72f)
                            .heightIn(max = (height * 0.36f).coerceAtMost(56.dp)),
                    )
                    1 -> Text(
                        text = fallbackTitle,
                        color = VelvetFg,
                        style = TextStyle(
                            fontSize = if (height >= 160.dp) 13.sp else 12.5.sp,
                            fontWeight = FontWeight.SemiBold,
                            lineHeight = 15.5.sp,
                            shadow = Shadow(
                                color = Color(0xCC000000),
                                offset = Offset(0f, 1.5f),
                                blurRadius = 6f,
                            ),
                        ),
                        maxLines = 2,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier
                            .padding(horizontal = 10.dp, vertical = 9.dp)
                            .widthIn(max = width * 0.86f),
                    )
                    else -> Spacer(Modifier.size(0.dp))
                }
            }
        }
        overlayContent?.invoke(this)

        // Crisp 9dp rounded focus ring rendered above thumbnail & scrim so it never washes out.
        if (ringAlpha > 0.01f) {
            Box(
                modifier = Modifier
                    .matchParentSize()
                    .border(
                        width = VelvetFocusBorderWidth,
                        color = focusRingColor.copy(alpha = ringAlpha),
                        shape = shape,
                    ),
            )
        }
    }
}

@Composable
fun VelvetToggle(
    checked: Boolean,
    onToggle: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val accent = LocalVelvetAccentColor.current
    val reduceMotion = LocalVelvetReduceMotion.current
    val interactionSource = remember { MutableInteractionSource() }
    val focused by interactionSource.collectIsFocusedAsState()
    val checkedColor = if (accent != VelvetFg) accent else VelvetFg
    val trackColor by animateColorAsState(
        targetValue = if (checked) checkedColor else Color(0x2EFFFFFF),
        animationSpec = tween(if (reduceMotion) 0 else VelvetFocusDurationMs, easing = VelvetEaseOut),
        label = "toggleTrack",
    )
    val thumbColor = if (checked) {
        if ((0.299f * checkedColor.red + 0.587f * checkedColor.green + 0.114f * checkedColor.blue) > 0.52f) {
            VelvetPureBlack
        } else {
            VelvetFg
        }
    } else {
        VelvetFg
    }
    val ringColor = if (accent != VelvetFg) accent.copy(alpha = 0.90f) else VelvetFocusRing
    val shape = RoundedCornerShape(PillRadius)
    Box(
        modifier = modifier
            .width(44.dp)
            .height(24.dp)
            .clip(shape)
            .background(trackColor)
            .then(
                if (focused) Modifier.border(VelvetFocusBorderWidth, ringColor, shape) else Modifier,
            )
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
    val containerShape = RoundedCornerShape(FocusCornerRadius + 2.dp)
    VelvetGlidingFocusBox(
        cornerRadius = FocusCornerRadius,
        fillColor = Color(0x24FFFFFF),
        borderColor = VelvetFocusRing,
        borderWidth = 1.5.dp,
        modifier = modifier
            .clip(containerShape)
            .background(Color(0x14FFFFFF))
            .padding(3.dp),
    ) {
        Row(
            horizontalArrangement = Arrangement.spacedBy(2.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            options.forEachIndexed { idx, label ->
                val selected = idx == selectedIndex
                val interactionSource = remember { MutableInteractionSource() }
                val focused by interactionSource.collectIsFocusedAsState()
                val bg by animateColorAsState(
                    targetValue = if (selected && !focused) VelvetActivePillFill else Color.Transparent,
                    animationSpec = tween(VelvetFocusDurationMs, easing = VelvetEaseOut),
                    label = "segPillBg",
                )
                val shape = RoundedCornerShape(FocusCornerRadius)
                Box(
                    modifier = Modifier
                        .glidingFocusTarget(key = idx)
                        .clip(shape)
                        .background(bg)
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
 * Seamless hero shimmer placeholder shown while Home / Anime / Detail loads (960x540dp safe).
 */
@Composable
fun VelvetSkeletonHero(
    modifier: Modifier = Modifier,
    height: Dp = 320.dp,
    startPadding: Dp = TvSafeMarginX,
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
                .background(Brush.verticalGradient(listOf(Color(0xFF0F0F14), VelvetPureBlack))),
        )
        Column(
            modifier = Modifier
                .align(Alignment.BottomStart)
                .padding(start = startPadding, bottom = 24.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            Box(
                modifier = Modifier
                    .width(96.dp)
                    .height(13.dp)
                    .clip(RoundedCornerShape(4.dp))
                    .background(brush),
            )
            Box(
                modifier = Modifier
                    .width(320.dp)
                    .height(34.dp)
                    .clip(RoundedCornerShape(6.dp))
                    .background(brush),
            )
            Box(
                modifier = Modifier
                    .width(240.dp)
                    .height(14.dp)
                    .clip(RoundedCornerShape(4.dp))
                    .background(brush),
            )
            Spacer(Modifier.height(4.dp))
            Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                Box(
                    modifier = Modifier
                        .width(108.dp)
                        .height(36.dp)
                        .clip(RoundedCornerShape(ButtonRadius))
                        .background(brush),
                )
                Box(
                    modifier = Modifier
                        .width(114.dp)
                        .height(36.dp)
                        .clip(RoundedCornerShape(ButtonRadius))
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
    cardWidth: Dp = 140.dp,
    cardHeight: Dp = 200.dp,
    count: Int = 6,
    titleWidth: Dp = 136.dp,
    startPadding: Dp = TvSafeMarginX,
) {
    val brush = rememberSkeletonBrush()
    Column(
        modifier = modifier.fillMaxWidth(),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Box(
            modifier = Modifier
                .padding(start = startPadding)
                .width(titleWidth)
                .height(16.dp)
                .clip(RoundedCornerShape(4.dp))
                .background(brush),
        )
        Row(
            modifier = Modifier.padding(start = startPadding),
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
