package com.velvet.tv.ui

import android.view.KeyEvent
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.focusable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsFocusedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.tv.material3.ExperimentalTvMaterial3Api
import androidx.tv.material3.Text
import com.velvet.tv.model.ContextMenuTarget
import com.velvet.tv.theme.PopoverRadius
import com.velvet.tv.theme.VelvetEaseOut
import com.velvet.tv.theme.VelvetFg
import com.velvet.tv.theme.VelvetFocusPillFill
import com.velvet.tv.theme.VelvetMuted
import com.velvet.tv.ui.components.VelvetFrostedPopover
import com.velvet.tv.ui.components.VelvetIcons

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
fun ContextMenuDialog(
    target: ContextMenuTarget,
    inMyList: Boolean,
    isWatched: Boolean = false,
    onResume: () -> Unit,
    onGoToSeries: () -> Unit,
    onToggleMyList: () -> Unit,
    onMarkWatched: () -> Unit,
    onRemoveFromRow: (() -> Unit)? = null,
    onDismiss: () -> Unit,
) {
    val firstFocus = remember { FocusRequester() }
    var visible by remember { mutableStateOf(false) }

    LaunchedEffect(target) {
        visible = true
        runCatching { firstFocus.requestFocus() }
    }

    val scrimAlpha by animateFloatAsState(
        targetValue = if (visible) 1f else 0f,
        animationSpec = tween(180, easing = VelvetEaseOut),
        label = "contextScrim",
    )
    val panelScale by animateFloatAsState(
        targetValue = if (visible) 1f else 0.94f,
        animationSpec = tween(200, easing = VelvetEaseOut),
        label = "contextScale",
    )

    val headerLabel = remember(target) {
        val base = target.item.title
        if (target.season != null && target.episode != null) {
            "$base  ·  S${target.season}:E${target.episode}"
        } else {
            base
        }
    }

    Box(
        modifier = Modifier
            .fillMaxSize()
            .graphicsLayer { alpha = scrimAlpha }
            .background(Color(0xA6000000))
            .onPreviewKeyEvent { event ->
                if (event.nativeKeyEvent.action == KeyEvent.ACTION_DOWN &&
                    (event.nativeKeyEvent.keyCode == KeyEvent.KEYCODE_BACK ||
                        event.nativeKeyEvent.keyCode == KeyEvent.KEYCODE_ESCAPE)
                ) {
                    onDismiss()
                    true
                } else {
                    false
                }
            },
        contentAlignment = Alignment.Center,
    ) {
        VelvetFrostedPopover(
            modifier = Modifier
                .width(340.dp)
                .graphicsLayer {
                    scaleX = panelScale
                    scaleY = panelScale
                    alpha = scrimAlpha
                },
            shape = RoundedCornerShape(PopoverRadius),
        ) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(14.dp),
                verticalArrangement = Arrangement.spacedBy(4.dp),
            ) {
                Text(
                    text = headerLabel,
                    color = VelvetMuted,
                    fontSize = 12.sp,
                    fontWeight = FontWeight.Medium,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.padding(horizontal = 12.dp, vertical = 6.dp),
                )

                ContextMenuRow(
                    label = if (target.isContinueWatching) {
                        if (target.item.mediaType == "tv") "Resume Episode" else "Resume"
                    } else {
                        "Play"
                    },
                    icon = VelvetIcons.Play,
                    onClick = {
                        onResume()
                        onDismiss()
                    },
                    modifier = Modifier.focusRequester(firstFocus),
                )

                ContextMenuRow(
                    label = if (target.item.mediaType == "tv") "Go to Series" else "More Info",
                    icon = VelvetIcons.Info,
                    onClick = {
                        onGoToSeries()
                        onDismiss()
                    },
                )

                ContextMenuRow(
                    label = if (inMyList) "Remove from My List" else "Add to My List",
                    icon = if (inMyList) VelvetIcons.Check else VelvetIcons.MyList,
                    onClick = {
                        onToggleMyList()
                        onDismiss()
                    },
                )

                ContextMenuRow(
                    label = if (isWatched) "Mark as Unwatched" else "Mark as Watched",
                    icon = VelvetIcons.Check,
                    onClick = {
                        onMarkWatched()
                        onDismiss()
                    },
                )

                if (onRemoveFromRow != null) {
                    Spacer(Modifier.height(4.dp))
                    Box(
                        modifier = Modifier
                            .fillMaxWidth()
                            .height(1.dp)
                            .padding(horizontal = 10.dp)
                            .background(Color(0x14FFFFFF)),
                    )
                    Spacer(Modifier.height(2.dp))
                    ContextMenuRow(
                        label = if (target.isContinueWatching) {
                            "Remove from Continue Watching"
                        } else {
                            "Remove from Row"
                        },
                        icon = VelvetIcons.Close,
                        tint = VelvetMuted,
                        onClick = {
                            onRemoveFromRow()
                            onDismiss()
                        },
                    )
                }
            }
        }
    }
}

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
private fun ContextMenuRow(
    label: String,
    icon: ImageVector,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    tint: Color = VelvetFg,
) {
    val interactionSource = remember { MutableInteractionSource() }
    val focused by interactionSource.collectIsFocusedAsState()
    val scale by animateFloatAsState(
        targetValue = if (focused) 1.015f else 1f,
        animationSpec = tween(130, easing = VelvetEaseOut),
        label = "contextRowScale",
    )
    val shape = RoundedCornerShape(10.dp)

    Row(
        modifier = modifier
            .fillMaxWidth()
            .graphicsLayer {
                scaleX = scale
                scaleY = scale
            }
            .clip(shape)
            .background(if (focused) VelvetFocusPillFill else Color.Transparent)
            .focusable(interactionSource = interactionSource)
            .clickable(interactionSource = interactionSource, indication = null, onClick = onClick)
            .padding(horizontal = 12.dp, vertical = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Image(
            imageVector = icon,
            contentDescription = null,
            colorFilter = ColorFilter.tint(if (focused) VelvetFg else tint),
            modifier = Modifier.size(18.dp),
        )
        Spacer(Modifier.width(12.dp))
        Text(
            text = label,
            color = if (focused) VelvetFg else tint,
            fontSize = 14.sp,
            fontWeight = if (focused) FontWeight.SemiBold else FontWeight.Medium,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}
