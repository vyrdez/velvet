package com.velvet.tv.ui

import android.view.KeyEvent
import androidx.activity.compose.BackHandler
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.focusGroup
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
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusProperties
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
import com.velvet.tv.theme.FocusCornerRadius
import com.velvet.tv.theme.PopoverRadius
import com.velvet.tv.theme.TvSafeMarginX
import com.velvet.tv.theme.TvSafeMarginY
import com.velvet.tv.theme.VelvetEaseOut
import com.velvet.tv.theme.VelvetFg
import com.velvet.tv.theme.VelvetMuted
import com.velvet.tv.theme.VelvetSecondaryText
import com.velvet.tv.ui.components.VelvetFrostedPopover
import com.velvet.tv.ui.components.VelvetGlidingFocusBox
import com.velvet.tv.ui.components.VelvetGlidingFocusScope
import com.velvet.tv.ui.components.VelvetIcons
import com.velvet.tv.ui.components.VelvetRegisterModalOverlay

@OptIn(ExperimentalTvMaterial3Api::class, ExperimentalComposeUiApi::class)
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
    VelvetRegisterModalOverlay(visible = true)
    BackHandler { onDismiss() }

    val firstFocus = remember { FocusRequester() }
    var visible by remember { mutableStateOf(false) }

    LaunchedEffect(target) {
        visible = true
        withFrameNanos { }
        withFrameNanos { }
        runCatching { firstFocus.requestFocus() }
    }

    val scrimAlpha by animateFloatAsState(
        targetValue = if (visible) 1f else 0f,
        animationSpec = tween(160, easing = VelvetEaseOut),
        label = "contextScrim",
    )
    val panelScale by animateFloatAsState(
        targetValue = if (visible) 1f else 0.96f,
        animationSpec = tween(180, easing = VelvetEaseOut),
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
            .background(Color(0xB8000000))
            .padding(horizontal = TvSafeMarginX, vertical = TvSafeMarginY)
            .onPreviewKeyEvent { event ->
                val native = event.nativeKeyEvent
                if (native.action == KeyEvent.ACTION_DOWN) {
                    when (native.keyCode) {
                        KeyEvent.KEYCODE_BACK,
                        KeyEvent.KEYCODE_DEL,
                        KeyEvent.KEYCODE_ESCAPE,
                        -> {
                            onDismiss()
                            return@onPreviewKeyEvent true
                        }
                        KeyEvent.KEYCODE_DPAD_LEFT,
                        KeyEvent.KEYCODE_DPAD_RIGHT,
                        -> return@onPreviewKeyEvent true
                    }
                }
                false
            }
            .clickable(
                interactionSource = remember { MutableInteractionSource() },
                indication = null,
                onClick = onDismiss,
            ),
        contentAlignment = Alignment.Center,
    ) {
        VelvetFrostedPopover(
            modifier = Modifier
                .width(348.dp)
                .graphicsLayer {
                    scaleX = panelScale
                    scaleY = panelScale
                    alpha = scrimAlpha
                }
                .focusGroup()
                .focusProperties { exit = { FocusRequester.Cancel } }
                .clickable(
                    interactionSource = remember { MutableInteractionSource() },
                    indication = null,
                    onClick = {},
                ),
            shape = RoundedCornerShape(PopoverRadius),
            blurDp = 24.dp,
        ) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(14.dp),
            ) {
                Text(
                    text = headerLabel,
                    color = VelvetSecondaryText,
                    fontSize = 12.5.sp,
                    fontWeight = FontWeight.SemiBold,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.padding(horizontal = 12.dp, vertical = 6.dp),
                )

                Spacer(Modifier.height(4.dp))

                VelvetGlidingFocusBox(
                    modifier = Modifier.fillMaxWidth(),
                    cornerRadius = FocusCornerRadius,
                ) {
                    Column(
                        modifier = Modifier.fillMaxWidth(),
                        verticalArrangement = Arrangement.spacedBy(3.dp),
                    ) {
                        ContextMenuRow(
                            key = "play",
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
                            key = "info",
                            label = if (target.item.mediaType == "tv") "Go to Series" else "More Info",
                            icon = VelvetIcons.Info,
                            onClick = {
                                onGoToSeries()
                                onDismiss()
                            },
                        )

                        ContextMenuRow(
                            key = "mylist",
                            label = if (inMyList) "Remove from My List" else "Add to My List",
                            icon = if (inMyList) VelvetIcons.Check else VelvetIcons.MyList,
                            onClick = {
                                onToggleMyList()
                                onDismiss()
                            },
                        )

                        ContextMenuRow(
                            key = "watched",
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
                                    .background(Color(0x16FFFFFF)),
                            )
                            Spacer(Modifier.height(2.dp))
                            ContextMenuRow(
                                key = "remove",
                                label = if (target.isContinueWatching) {
                                    "Remove from Continue Watching"
                                } else {
                                    "Remove from Row"
                                },
                                icon = VelvetIcons.Trash,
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
    }
}

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
private fun VelvetGlidingFocusScope.ContextMenuRow(
    key: String,
    label: String,
    icon: ImageVector,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    tint: Color = VelvetSecondaryText,
) {
    val interactionSource = remember { MutableInteractionSource() }
    val focused by interactionSource.collectIsFocusedAsState()
    val shape = RoundedCornerShape(FocusCornerRadius)

    Row(
        modifier = modifier
            .fillMaxWidth()
            .glidingFocusTarget(key)
            .clip(shape)
            .clickable(interactionSource = interactionSource, indication = null, onClick = onClick)
            .padding(horizontal = 12.dp, vertical = 11.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Image(
            imageVector = icon,
            contentDescription = null,
            colorFilter = ColorFilter.tint(if (focused) VelvetFg else tint),
            modifier = Modifier.size(17.dp),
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
