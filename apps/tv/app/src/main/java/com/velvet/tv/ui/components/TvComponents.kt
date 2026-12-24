package com.velvet.tv.ui.components

import android.view.KeyEvent
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.focusable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsFocusedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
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
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.Shape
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
import com.velvet.tv.theme.VelvetFaint
import com.velvet.tv.theme.VelvetFg
import com.velvet.tv.theme.VelvetFocusBorderWidth
import com.velvet.tv.theme.VelvetFocusDurationMs
import com.velvet.tv.theme.VelvetFocusScale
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
    val scale by animateFloatAsState(
        targetValue = if (focused && enabled) 1.04f else 1f,
        animationSpec = tween(VelvetFocusDurationMs, easing = VelvetEaseOut),
        label = "primaryPillScale",
    )
    Row(
        modifier = modifier
            .graphicsLayer {
                scaleX = scale
                scaleY = scale
            }
            .clip(RoundedCornerShape(PillRadius))
            .background(if (enabled) VelvetFg else VelvetFg.copy(alpha = 0.45f))
            .then(
                if (focused) {
                    Modifier.border(VelvetFocusBorderWidth, VelvetFg, RoundedCornerShape(PillRadius))
                } else {
                    Modifier
                }
            )
            .focusable(enabled = enabled, interactionSource = interactionSource)
            .clickable(enabled = enabled, interactionSource = interactionSource, indication = null, onClick = onClick)
            .padding(horizontal = 20.dp, vertical = 10.dp),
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
    val scale by animateFloatAsState(
        targetValue = if (focused && enabled) 1.04f else 1f,
        animationSpec = tween(VelvetFocusDurationMs, easing = VelvetEaseOut),
        label = "secondaryPillScale",
    )
    val bg = when {
        focused -> Color(0x33FFFFFF)
        active -> VelvetActivePillFill
        else -> VelvetSecondaryFill
    }
    Row(
        modifier = modifier
            .graphicsLayer {
                scaleX = scale
                scaleY = scale
            }
            .clip(RoundedCornerShape(PillRadius))
            .background(bg)
            .then(
                if (focused) {
                    Modifier.border(1.5.dp, VelvetFg, RoundedCornerShape(PillRadius))
                } else {
                    Modifier
                }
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
    content: @Composable BoxScope.() -> Unit,
) {
    Box(
        modifier = modifier
            .clip(shape)
            .background(VelvetPopoverGlass)
            .border(BorderStroke(1.dp, VelvetPopoverBorder), shape),
        content = content,
    )
}

@Composable
fun VelvetModalSurface(
    modifier: Modifier = Modifier,
    shape: Shape = RoundedCornerShape(ModalRadius),
    content: @Composable BoxScope.() -> Unit,
) {
    Box(
        modifier = modifier
            .clip(shape)
            .background(VelvetModalGlass)
            .border(BorderStroke(1.dp, VelvetModalBorder), shape),
        content = content,
    )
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
    val scale by animateFloatAsState(
        targetValue = if (focused) VelvetFocusScale else 1f,
        animationSpec = tween(VelvetFocusDurationMs, easing = VelvetEaseOut),
        label = "mediaCardScale",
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
            .clip(shape)
            .background(VelvetElevated)
            .then(
                if (focused) {
                    Modifier.border(VelvetFocusBorderWidth, VelvetFg, shape)
                } else {
                    Modifier
                }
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
    val trackColor = if (checked) VelvetFg else Color(0x33FFFFFF)
    val thumbColor = if (checked) VelvetPureBlack else VelvetFg
    Box(
        modifier = modifier
            .width(44.dp)
            .height(24.dp)
            .clip(RoundedCornerShape(PillRadius))
            .background(trackColor)
            .then(
                if (focused) Modifier.border(2.dp, VelvetFg, RoundedCornerShape(PillRadius)) else Modifier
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
            Box(
                modifier = Modifier
                    .clip(RoundedCornerShape(PillRadius))
                    .background(if (selected) VelvetActivePillFill else Color.Transparent)
                    .then(
                        if (focused) Modifier.border(1.5.dp, VelvetFg, RoundedCornerShape(PillRadius)) else Modifier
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

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
fun VelvetRemoteHintBar(
    hints: List<Pair<String, String>>,
    modifier: Modifier = Modifier,
) {
    Row(
        modifier = modifier
            .clip(RoundedCornerShape(PillRadius))
            .background(Color(0xC8000000))
            .padding(horizontal = 14.dp, vertical = 6.dp),
        horizontalArrangement = Arrangement.spacedBy(18.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        hints.forEach { (key, action) ->
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                Box(
                    modifier = Modifier
                        .clip(RoundedCornerShape(4.dp))
                        .background(Color(0x1FFFFFFF))
                        .padding(horizontal = 6.dp, vertical = 2.dp),
                ) {
                    Text(
                        text = key,
                        color = VelvetFg,
                        fontSize = 10.sp,
                        fontWeight = FontWeight.SemiBold,
                    )
                }
                Text(
                    text = action,
                    color = VelvetFaint,
                    fontSize = 11.sp,
                )
            }
        }
    }
}
