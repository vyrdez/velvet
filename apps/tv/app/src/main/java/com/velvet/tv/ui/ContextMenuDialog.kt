package com.velvet.tv.ui

import android.view.KeyEvent
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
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
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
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
import com.velvet.tv.theme.VelvetFg
import com.velvet.tv.theme.VelvetMuted
import com.velvet.tv.theme.VelvetRed
import com.velvet.tv.ui.components.VelvetFrostedPopover
import com.velvet.tv.ui.components.VelvetIcons
import com.velvet.tv.ui.components.VelvetRemoteHintBar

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

    LaunchedEffect(target) {
        runCatching { firstFocus.requestFocus() }
    }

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
            .background(Color(0xCC000000))
            .onPreviewKeyEvent { event ->
                if (event.nativeKeyEvent.action == KeyEvent.ACTION_DOWN &&
                    event.nativeKeyEvent.keyCode == KeyEvent.KEYCODE_BACK
                ) {
                    onDismiss()
                    true
                } else {
                    false
                }
            },
    ) {
        VelvetFrostedPopover(
            modifier = Modifier
                .align(Alignment.Center)
                .width(340.dp),
            shape = RoundedCornerShape(PopoverRadius),
        ) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(16.dp),
                verticalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                Text(
                    text = headerLabel,
                    color = VelvetMuted,
                    fontSize = 12.sp,
                    fontWeight = FontWeight.Medium,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.padding(horizontal = 10.dp, vertical = 4.dp),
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
                    Spacer(Modifier.height(2.dp))
                    ContextMenuRow(
                        label = if (target.isContinueWatching) {
                            "Remove from Continue Watching"
                        } else {
                            "Remove from Row"
                        },
                        icon = VelvetIcons.Close,
                        tint = VelvetRed,
                        onClick = {
                            onRemoveFromRow()
                            onDismiss()
                        },
                    )
                }
            }
        }

        Box(
            modifier = Modifier
                .align(Alignment.BottomCenter)
                .padding(bottom = 28.dp)
                .clip(RoundedCornerShape(999.dp))
                .background(Color(0xE608080B))
                .border(1.dp, Color(0x1FFFFFFF), RoundedCornerShape(999.dp))
                .padding(horizontal = 16.dp, vertical = 2.dp),
        ) {
            VelvetRemoteHintBar(
                hints = listOf(
                    "▲▼" to "Move",
                    "OK" to "Select",
                    "Hold OK" to "Open Menu",
                    "Back" to "Cancel",
                ),
            )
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
    val shape = RoundedCornerShape(10.dp)

    Row(
        modifier = modifier
            .fillMaxWidth()
            .clip(shape)
            .background(if (focused) Color(0x21FFFFFF) else Color.Transparent)
            .then(
                if (focused) {
                    Modifier.border(1.dp, Color(0x4DFFFFFF), shape)
                } else {
                    Modifier
                }
            )
            .focusable(interactionSource = interactionSource)
            .clickable(interactionSource = interactionSource, indication = null, onClick = onClick)
            .padding(horizontal = 12.dp, vertical = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Image(
            imageVector = icon,
            contentDescription = null,
            colorFilter = ColorFilter.tint(tint),
            modifier = Modifier.size(18.dp),
        )
        Spacer(Modifier.width(12.dp))
        Text(
            text = label,
            color = tint,
            fontSize = 14.sp,
            fontWeight = if (focused) FontWeight.SemiBold else FontWeight.Medium,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}
