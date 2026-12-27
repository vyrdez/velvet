package com.velvet.tv.ui

import android.view.KeyEvent
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.focusGroup
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsFocusedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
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
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.input.key.onKeyEvent
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.tv.material3.ExperimentalTvMaterial3Api
import androidx.tv.material3.Text
import com.velvet.tv.model.AudioTrackOption
import com.velvet.tv.model.SubtitleTrackOption
import com.velvet.tv.model.SubtitleVariant
import com.velvet.tv.theme.FocusCornerRadius
import com.velvet.tv.theme.PillRadius
import com.velvet.tv.theme.VelvetEaseOut
import com.velvet.tv.theme.VelvetFaint
import com.velvet.tv.theme.VelvetFg
import com.velvet.tv.theme.VelvetFocusDurationMs
import com.velvet.tv.theme.VelvetFocusFloatSpring
import com.velvet.tv.theme.VelvetFocusRingSoft
import com.velvet.tv.theme.VelvetHighlightSpring
import com.velvet.tv.theme.VelvetMuted
import com.velvet.tv.ui.components.VelvetFrostedPopover
import com.velvet.tv.ui.components.VelvetIcons
import com.velvet.tv.ui.components.VelvetSlidingPillHighlight
import java.util.Locale

enum class PlayerPopover {
    None,
    AudioSubtitles,
    VideoQuality,
    Speed,
    Stats,
}

data class QualityOption(
    val key: String,
    val label: String,
    val badge: String,
)

val DefaultQualityOptions = listOf(
    QualityOption(key = "auto", label = "Auto", badge = "Best"),
    QualityOption(key = "4k", label = "4K", badge = "2160p"),
    QualityOption(key = "1440p", label = "1440p", badge = "QHD"),
    QualityOption(key = "1080p", label = "1080p", badge = "FHD"),
    QualityOption(key = "720p", label = "720p", badge = "HD"),
)

val PlayerSpeedOptions = listOf(0.5f, 0.75f, 1.0f, 1.25f, 1.5f, 1.75f, 2.0f)

data class PlayerStreamStats(
    val tierLabel: String,
    val providerLabel: String,
    val resolutionLabel: String,
    val videoCodecLabel: String,
    val audioCodecLabel: String,
    val frameRateLabel: String?,
    val hdrLabel: String?,
    val bufferedAheadSecs: Int,
    val tunnelingEnabled: Boolean,
    val isP2p: Boolean,
    val peersLive: Int,
    val speedMbps: Double,
    val downloadedMb: Double,
    val progressPct: Double,
    val fileName: String,
)

private val PopoverListRowHeight = 36.dp
private val PopoverListRowGap = 4.dp
private val DividerHairline = Color(0x16FFFFFF)

private val SubtitleColorChoices = listOf(
    "#FFFFFF" to "White",
    "#FDE047" to "Yellow",
    "#67E8F9" to "Cyan",
    "#6EE7B7" to "Mint",
    "#FDA4AF" to "Rose",
)

private val SubtitleEdgeChoices = listOf(
    "drop_shadow" to "Shadow",
    "outline" to "Outline",
    "raised" to "Raised",
    "none" to "None",
)

private val SubtitleBgOpacityChoices = listOf(0, 25, 50, 75)

private val PopoverRowFocusSheen = Color(0x18FFFFFF)
private val PopoverRowSelectedSheen = Color(0x0DFFFFFF)

@OptIn(ExperimentalComposeUiApi::class)
private fun Modifier.popoverFocusTrap(
    onDismiss: () -> Unit,
    dismissOnLeft: Boolean = false,
): Modifier = this
    .focusGroup()
    .focusProperties {
        exit = { FocusRequester.Cancel }
    }
    .onPreviewKeyEvent { event ->
        val native = event.nativeKeyEvent
        if (native.action == KeyEvent.ACTION_DOWN &&
            (native.keyCode == KeyEvent.KEYCODE_BACK ||
                native.keyCode == KeyEvent.KEYCODE_ESCAPE ||
                native.keyCode == KeyEvent.KEYCODE_DEL ||
                (dismissOnLeft && native.keyCode == KeyEvent.KEYCODE_DPAD_LEFT))
        ) {
            onDismiss()
            true
        } else {
            false
        }
    }

@Composable
private fun PopoverGlidingAccentBar(
    targetOffsetY: Dp,
    itemHeight: Dp,
    visible: Boolean,
    modifier: Modifier = Modifier,
) {
    val animatedY by animateDpAsState(
        targetValue = targetOffsetY,
        animationSpec = VelvetHighlightSpring,
        label = "popoverAccentY",
    )
    val animatedAlpha by animateFloatAsState(
        targetValue = if (visible) 1f else 0f,
        animationSpec = tween(VelvetFocusDurationMs, easing = VelvetEaseOut),
        label = "popoverAccentAlpha",
    )
    Box(
        modifier = modifier
            .offset { IntOffset(0, animatedY.roundToPx()) }
            .height(itemHeight)
            .width(3.dp)
            .padding(vertical = 9.dp)
            .graphicsLayer { alpha = animatedAlpha }
            .clip(RoundedCornerShape(PillRadius))
            .background(VelvetFg),
    )
}

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
fun AudioSubtitlesPopover(
    audioTracks: List<AudioTrackOption>,
    subtitleTracks: List<SubtitleTrackOption>,
    variants: List<SubtitleVariant>,
    subtitleOffsetSec: Float,
    audioOffsetSec: Float,
    subtitleFontSize: Int,
    subtitleColorHex: String,
    subtitleEdgeStyle: String,
    subtitleBgOpacity: Int,
    onSelectAudio: (AudioTrackOption) -> Unit,
    onSelectSubtitle: (SubtitleTrackOption) -> Unit,
    onSelectVariant: (SubtitleVariant) -> Unit,
    onAdjustSubtitleOffset: (Float) -> Unit,
    onAdjustAudioOffset: (Float) -> Unit,
    onChangeSubtitleFontSize: (Int) -> Unit,
    onChangeSubtitleColor: (String) -> Unit,
    onChangeSubtitleEdgeStyle: (String) -> Unit,
    onChangeSubtitleBgOpacity: (Int) -> Unit,
    onDismiss: () -> Unit,
    modifier: Modifier = Modifier,
) {
    var showVariants by remember { mutableStateOf(false) }
    var showSyncAndStyle by remember { mutableStateOf(false) }
    val firstFocusRequester = remember { FocusRequester() }

    LaunchedEffect(Unit) {
        withFrameNanos { }
        withFrameNanos { }
        runCatching { firstFocusRequester.requestFocus() }
    }

    val colorIdx = remember(subtitleColorHex) {
        SubtitleColorChoices.indexOfFirst { it.first.equals(subtitleColorHex, ignoreCase = true) }
            .let { if (it >= 0) it else 0 }
    }
    val edgeIdx = remember(subtitleEdgeStyle) {
        SubtitleEdgeChoices.indexOfFirst { it.first.equals(subtitleEdgeStyle, ignoreCase = true) }
            .let { if (it >= 0) it else 0 }
    }
    val bgIdx = remember(subtitleBgOpacity) {
        SubtitleBgOpacityChoices.indexOfFirst { it == subtitleBgOpacity }
            .let { if (it >= 0) it else 0 }
    }

    VelvetFrostedPopover(
        blurDp = 24.dp,
        modifier = modifier
            .width(484.dp)
            .popoverFocusTrap(onDismiss),
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .heightIn(max = 356.dp),
        ) {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 16.dp, vertical = 14.dp),
            ) {
                // Audio column
                Column(
                    modifier = Modifier
                        .weight(1f)
                        .padding(end = 12.dp),
                    verticalArrangement = Arrangement.spacedBy(3.dp),
                ) {
                    Text(
                        text = "Audio",
                        color = VelvetFg,
                        fontSize = 13.sp,
                        fontWeight = FontWeight.SemiBold,
                        modifier = Modifier.padding(bottom = 6.dp, start = 8.dp),
                    )
                    Column(
                        modifier = Modifier
                            .fillMaxWidth()
                            .heightIn(max = 172.dp)
                            .verticalScroll(rememberScrollState()),
                        verticalArrangement = Arrangement.spacedBy(3.dp),
                    ) {
                        audioTracks.forEachIndexed { idx, track ->
                            PopoverOptionRow(
                                label = track.label,
                                trailingText = track.channels,
                                selected = track.isSelected,
                                onClick = { onSelectAudio(track) },
                                modifier = if (idx == 0) {
                                    Modifier.focusRequester(firstFocusRequester)
                                } else {
                                    Modifier
                                },
                            )
                        }
                    }
                }

                // Hairline divider
                Box(
                    modifier = Modifier
                        .width(1.dp)
                        .height(166.dp)
                        .background(DividerHairline),
                )

                // Subtitles column
                Column(
                    modifier = Modifier
                        .weight(1f)
                        .padding(start = 12.dp),
                    verticalArrangement = Arrangement.spacedBy(3.dp),
                ) {
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(bottom = 5.dp, start = 8.dp),
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Text(
                            text = "Subtitles",
                            color = VelvetFg,
                            fontSize = 13.sp,
                            fontWeight = FontWeight.SemiBold,
                        )
                        if (variants.isNotEmpty()) {
                            PopoverCompactButton(
                                label = "Variants",
                                active = showVariants,
                                onClick = { showVariants = !showVariants },
                            )
                        }
                    }

                    Column(
                        modifier = Modifier
                            .fillMaxWidth()
                            .heightIn(max = 172.dp)
                            .verticalScroll(rememberScrollState()),
                        verticalArrangement = Arrangement.spacedBy(3.dp),
                    ) {
                        subtitleTracks.forEach { track ->
                            PopoverOptionRow(
                                label = track.label,
                                trailingText = null,
                                selected = track.isSelected,
                                onClick = { onSelectSubtitle(track) },
                            )
                        }

                        AnimatedVisibility(
                            visible = showVariants && variants.isNotEmpty(),
                            enter = expandVertically(tween(150, easing = VelvetEaseOut)) + fadeIn(tween(110)),
                            exit = shrinkVertically(tween(110, easing = VelvetEaseOut)) + fadeOut(tween(90)),
                        ) {
                            Column(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .padding(top = 6.dp),
                                verticalArrangement = Arrangement.spacedBy(3.dp),
                            ) {
                                Box(
                                    modifier = Modifier
                                        .fillMaxWidth()
                                        .height(1.dp)
                                        .background(DividerHairline),
                                )
                                Text(
                                    text = "Variants",
                                    color = VelvetFaint,
                                    fontSize = 10.sp,
                                    fontWeight = FontWeight.Medium,
                                    modifier = Modifier.padding(top = 4.dp, bottom = 2.dp, start = 8.dp),
                                )
                                variants.forEach { variant ->
                                    PopoverOptionRow(
                                        label = variant.label,
                                        trailingText = null,
                                        selected = variant.isSelected,
                                        onClick = { onSelectVariant(variant) },
                                    )
                                }
                            }
                        }
                    }
                }
            }

            // Bottom hairline + expandable Sync & Appearance controls
            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .height(1.dp)
                    .background(DividerHairline),
            )

            ExpandableSectionRow(
                label = "Sync & Subtitle Appearance",
                summary = buildString {
                    if (kotlin.math.abs(subtitleOffsetSec) >= 0.05f) {
                        append(String.format(Locale.US, "%+.1fs · ", subtitleOffsetSec))
                    }
                    append("${subtitleFontSize}sp · ${SubtitleColorChoices[colorIdx].second}")
                },
                expanded = showSyncAndStyle,
                onClick = { showSyncAndStyle = !showSyncAndStyle },
            )

            AnimatedVisibility(
                visible = showSyncAndStyle,
                enter = expandVertically(tween(150, easing = VelvetEaseOut)) + fadeIn(tween(110)),
                exit = shrinkVertically(tween(110, easing = VelvetEaseOut)) + fadeOut(tween(90)),
            ) {
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .heightIn(max = 136.dp)
                        .verticalScroll(rememberScrollState())
                        .padding(start = 16.dp, end = 16.dp, bottom = 12.dp),
                    verticalArrangement = Arrangement.spacedBy(7.dp),
                ) {
                    OffsetStepperRow(
                        label = "Subtitle sync",
                        offsetSec = subtitleOffsetSec,
                        onDecrease = { onAdjustSubtitleOffset(-0.1f) },
                        onIncrease = { onAdjustSubtitleOffset(0.1f) },
                        onReset = { onAdjustSubtitleOffset(-subtitleOffsetSec) },
                    )
                    OffsetStepperRow(
                        label = "Audio sync",
                        offsetSec = audioOffsetSec,
                        onDecrease = { onAdjustAudioOffset(-0.1f) },
                        onIncrease = { onAdjustAudioOffset(0.1f) },
                        onReset = { onAdjustAudioOffset(-audioOffsetSec) },
                    )
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.SpaceBetween,
                    ) {
                        Text(
                            text = "Font size",
                            color = VelvetMuted,
                            fontSize = 12.sp,
                        )
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(6.dp),
                        ) {
                            PopoverCompactButton(
                                label = "A−",
                                active = false,
                                onClick = { onChangeSubtitleFontSize((subtitleFontSize - 2).coerceIn(18, 36)) },
                            )
                            Text(
                                text = "${subtitleFontSize}sp",
                                color = VelvetFg,
                                fontSize = 12.sp,
                                fontWeight = FontWeight.SemiBold,
                                modifier = Modifier.width(42.dp),
                            )
                            PopoverCompactButton(
                                label = "A+",
                                active = false,
                                onClick = { onChangeSubtitleFontSize((subtitleFontSize + 2).coerceIn(18, 36)) },
                            )
                        }
                    }
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.SpaceBetween,
                    ) {
                        Text(
                            text = "Appearance",
                            color = VelvetMuted,
                            fontSize = 12.sp,
                        )
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(6.dp),
                        ) {
                            val currentColor = SubtitleColorChoices[colorIdx]
                            PopoverColorButton(
                                label = currentColor.second,
                                colorHex = currentColor.first,
                                onClick = {
                                    val next = SubtitleColorChoices[(colorIdx + 1) % SubtitleColorChoices.size]
                                    onChangeSubtitleColor(next.first)
                                },
                            )
                            val currentEdge = SubtitleEdgeChoices[edgeIdx]
                            PopoverCompactButton(
                                label = currentEdge.second,
                                active = currentEdge.first != "none",
                                onClick = {
                                    val next = SubtitleEdgeChoices[(edgeIdx + 1) % SubtitleEdgeChoices.size]
                                    onChangeSubtitleEdgeStyle(next.first)
                                },
                            )
                            val currentBg = SubtitleBgOpacityChoices[bgIdx]
                            PopoverCompactButton(
                                label = "BG ${currentBg}%",
                                active = currentBg > 0,
                                onClick = {
                                    val next = SubtitleBgOpacityChoices[(bgIdx + 1) % SubtitleBgOpacityChoices.size]
                                    onChangeSubtitleBgOpacity(next)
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
fun VideoQualityPopover(
    options: List<QualityOption>,
    selectedKey: String,
    activeStreamBadge: String,
    sourceCount: Int,
    onSelectQuality: (QualityOption) -> Unit,
    onOpenSourceChooser: (() -> Unit)?,
    onDismiss: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val firstFocusRequester = remember { FocusRequester() }
    val selectedIdx = options.indexOfFirst { it.key.equals(selectedKey, ignoreCase = true) }.coerceAtLeast(0)
    var focusedIdx by remember { mutableIntStateOf(-1) }
    val highlightIdx = if (focusedIdx in options.indices) focusedIdx else selectedIdx

    LaunchedEffect(Unit) {
        withFrameNanos { }
        withFrameNanos { }
        runCatching { firstFocusRequester.requestFocus() }
    }

    VelvetFrostedPopover(
        blurDp = 24.dp,
        modifier = modifier
            .width(276.dp)
            .popoverFocusTrap(onDismiss),
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 14.dp, vertical = 14.dp),
        ) {
            Text(
                text = "Quality & Sources",
                color = VelvetFg,
                fontSize = 13.sp,
                fontWeight = FontWeight.SemiBold,
                modifier = Modifier.padding(start = 6.dp),
            )
            Spacer(Modifier.height(2.dp))
            Text(
                text = activeStreamBadge.ifBlank { "Adaptive playback" },
                color = VelvetMuted,
                fontSize = 11.sp,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.padding(start = 6.dp),
            )

            Spacer(Modifier.height(10.dp))

            // Smooth gliding sheen + crisp thin white leading accent bar (zero clunky box border)
            Box(modifier = Modifier.fillMaxWidth()) {
                val targetY = (PopoverListRowHeight + PopoverListRowGap) * highlightIdx
                VelvetSlidingPillHighlight(
                    targetOffsetY = targetY,
                    itemHeight = PopoverListRowHeight,
                    cornerRadius = FocusCornerRadius,
                    color = if (focusedIdx >= 0) PopoverRowFocusSheen else PopoverRowSelectedSheen,
                    borderColor = Color.Transparent,
                    visible = true,
                    modifier = Modifier.fillMaxWidth(),
                )
                PopoverGlidingAccentBar(
                    targetOffsetY = targetY,
                    itemHeight = PopoverListRowHeight,
                    visible = focusedIdx >= 0,
                )
                Column(verticalArrangement = Arrangement.spacedBy(PopoverListRowGap)) {
                    options.forEachIndexed { idx, opt ->
                        val badgeText = if (opt.key == "auto" && activeStreamBadge.isNotBlank()) {
                            activeStreamBadge
                        } else {
                            opt.badge
                        }
                        val isSelected = opt.key.equals(selectedKey, ignoreCase = true)
                        SlidingListRow(
                            label = opt.label,
                            trailingText = badgeText,
                            selected = isSelected,
                            focused = focusedIdx == idx,
                            onFocusChanged = { hasFocus ->
                                if (hasFocus) focusedIdx = idx
                                else if (focusedIdx == idx) focusedIdx = -1
                            },
                            onClick = { onSelectQuality(opt) },
                            modifier = if (idx == selectedIdx) {
                                Modifier.focusRequester(firstFocusRequester)
                            } else {
                                Modifier
                            },
                        )
                    }
                }
            }

            if (onOpenSourceChooser != null) {
                Spacer(Modifier.height(10.dp))
                Box(
                    modifier = Modifier
                        .fillMaxWidth()
                        .height(1.dp)
                        .background(DividerHairline),
                )
                Spacer(Modifier.height(8.dp))
                PopoverActionRow(
                    icon = VelvetIcons.Sources,
                    label = "All Sources",
                    trailingText = if (sourceCount > 0) "$sourceCount →" else "→",
                    onClick = onOpenSourceChooser,
                )
            }
        }
    }
}

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
fun PlaybackSpeedPopover(
    currentSpeed: Float,
    onSelectSpeed: (Float) -> Unit,
    onDismiss: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val firstFocusRequester = remember { FocusRequester() }
    val selectedIdx = PlayerSpeedOptions
        .indexOfFirst { kotlin.math.abs(it - currentSpeed) < 0.01f }
        .coerceAtLeast(0)
    var focusedIdx by remember { mutableIntStateOf(-1) }
    val highlightIdx = if (focusedIdx in PlayerSpeedOptions.indices) focusedIdx else selectedIdx

    LaunchedEffect(Unit) {
        withFrameNanos { }
        withFrameNanos { }
        runCatching { firstFocusRequester.requestFocus() }
    }

    VelvetFrostedPopover(
        blurDp = 24.dp,
        modifier = modifier
            .width(214.dp)
            .popoverFocusTrap(onDismiss),
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 14.dp, vertical = 14.dp),
        ) {
            Text(
                text = "Playback Speed",
                color = VelvetFg,
                fontSize = 13.sp,
                fontWeight = FontWeight.SemiBold,
                modifier = Modifier.padding(start = 6.dp, bottom = 10.dp),
            )
            Box(modifier = Modifier.fillMaxWidth()) {
                val targetY = (PopoverListRowHeight + PopoverListRowGap) * highlightIdx
                VelvetSlidingPillHighlight(
                    targetOffsetY = targetY,
                    itemHeight = PopoverListRowHeight,
                    cornerRadius = FocusCornerRadius,
                    color = if (focusedIdx >= 0) PopoverRowFocusSheen else PopoverRowSelectedSheen,
                    borderColor = Color.Transparent,
                    visible = true,
                    modifier = Modifier.fillMaxWidth(),
                )
                PopoverGlidingAccentBar(
                    targetOffsetY = targetY,
                    itemHeight = PopoverListRowHeight,
                    visible = focusedIdx >= 0,
                )
                Column(verticalArrangement = Arrangement.spacedBy(PopoverListRowGap)) {
                    PlayerSpeedOptions.forEachIndexed { idx, speed ->
                        val isSelected = idx == selectedIdx
                        val label = formatSpeedLabel(speed)
                        val note = if (kotlin.math.abs(speed - 1.0f) < 0.01f) "Normal" else null
                        SlidingListRow(
                            label = label,
                            trailingText = note,
                            selected = isSelected,
                            focused = focusedIdx == idx,
                            onFocusChanged = { hasFocus ->
                                if (hasFocus) focusedIdx = idx
                                else if (focusedIdx == idx) focusedIdx = -1
                            },
                            onClick = { onSelectSpeed(speed) },
                            modifier = if (idx == selectedIdx) {
                                Modifier.focusRequester(firstFocusRequester)
                            } else {
                                Modifier
                            },
                        )
                    }
                }
            }
        }
    }
}

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
fun StreamStatsPopover(
    stats: PlayerStreamStats,
    onDismiss: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val closeFocusRequester = remember { FocusRequester() }

    LaunchedEffect(Unit) {
        var focused = false
        for (attempt in 0 until 6) {
            withFrameNanos { }
            if (attempt >= 1) {
                focused = runCatching { closeFocusRequester.requestFocus() }.isSuccess
                if (focused) break
            }
        }
    }

    VelvetFrostedPopover(
        blurDp = 24.dp,
        modifier = modifier
            .width(332.dp)
            .popoverFocusTrap(onDismiss = onDismiss, dismissOnLeft = true),
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 16.dp, vertical = 14.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(
                    text = "Stream Info",
                    color = VelvetFg,
                    fontSize = 13.sp,
                    fontWeight = FontWeight.SemiBold,
                )
                PopoverCompactButton(
                    label = "Close",
                    active = false,
                    onClick = onDismiss,
                    modifier = Modifier
                        .focusRequester(closeFocusRequester)
                        .onKeyEvent { event ->
                            val native = event.nativeKeyEvent
                            if (native.action == KeyEvent.ACTION_DOWN &&
                                (native.keyCode == KeyEvent.KEYCODE_DPAD_CENTER ||
                                    native.keyCode == KeyEvent.KEYCODE_ENTER ||
                                    native.keyCode == KeyEvent.KEYCODE_NUMPAD_ENTER ||
                                    native.keyCode == KeyEvent.KEYCODE_DPAD_LEFT)
                            ) {
                                onDismiss()
                                true
                            } else {
                                false
                            }
                        },
                )
            }

            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .height(1.dp)
                    .background(DividerHairline),
            )

            StatsKeyValueRow(
                label = "Source",
                value = listOf(stats.tierLabel, stats.providerLabel)
                    .filter { it.isNotBlank() }
                    .joinToString(" · "),
            )
            StatsKeyValueRow(
                label = "Video",
                value = listOfNotNull(
                    stats.resolutionLabel.takeIf { it.isNotBlank() },
                    stats.videoCodecLabel.takeIf { it.isNotBlank() },
                    stats.hdrLabel?.takeIf { it.isNotBlank() },
                    stats.frameRateLabel?.takeIf { it.isNotBlank() },
                ).joinToString(" · "),
            )
            StatsKeyValueRow(
                label = "Audio",
                value = stats.audioCodecLabel.ifBlank { "Auto" },
            )
            StatsKeyValueRow(
                label = "Buffer",
                value = "+${stats.bufferedAheadSecs}s · Tunneling ${if (stats.tunnelingEnabled) "On" else "Off"}",
            )
            if (stats.isP2p) {
                StatsKeyValueRow(
                    label = "P2P Swarm",
                    value = String.format(
                        Locale.US,
                        "%d %s · %.1f Mbps · %.0f MB (%.0f%%)",
                        stats.peersLive,
                        if (stats.peersLive == 1) "peer" else "peers",
                        stats.speedMbps,
                        stats.downloadedMb,
                        stats.progressPct,
                    ),
                )
            }
            if (stats.fileName.isNotBlank()) {
                Box(
                    modifier = Modifier
                        .fillMaxWidth()
                        .height(1.dp)
                        .background(DividerHairline),
                )
                Text(
                    text = stats.fileName,
                    color = VelvetFaint,
                    fontSize = 10.sp,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
    }
}

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
private fun StatsKeyValueRow(
    label: String,
    value: String,
) {
    Row(
        modifier = Modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.SpaceBetween,
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            text = label,
            color = VelvetMuted,
            fontSize = 11.sp,
            maxLines = 1,
        )
        Spacer(Modifier.width(12.dp))
        Text(
            text = value.ifBlank { "—" },
            color = VelvetFg,
            fontSize = 11.sp,
            fontWeight = FontWeight.Medium,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
private fun SlidingListRow(
    label: String,
    trailingText: String?,
    selected: Boolean,
    focused: Boolean,
    onFocusChanged: (Boolean) -> Unit,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val interactionSource = remember { MutableInteractionSource() }
    val scale by animateFloatAsState(
        targetValue = if (focused) 1.015f else 1.0f,
        animationSpec = VelvetFocusFloatSpring,
        label = "slidingRowScale",
    )
    Row(
        modifier = modifier
            .fillMaxWidth()
            .height(PopoverListRowHeight)
            .clip(RoundedCornerShape(FocusCornerRadius))
            .graphicsLayer {
                scaleX = scale
                scaleY = scale
            }
            .onFocusChanged { onFocusChanged(it.isFocused) }
            .clickable(interactionSource = interactionSource, indication = null, onClick = onClick)
            .padding(horizontal = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(
            modifier = Modifier.size(15.dp),
            contentAlignment = Alignment.Center,
        ) {
            if (selected) {
                Image(
                    imageVector = VelvetIcons.Check,
                    contentDescription = null,
                    modifier = Modifier.size(13.dp),
                    colorFilter = ColorFilter.tint(VelvetFg),
                )
            }
        }
        Spacer(Modifier.width(7.dp))
        Text(
            text = label,
            color = if (selected || focused) VelvetFg else VelvetMuted,
            fontSize = 12.sp,
            fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Medium,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.weight(1f),
        )
        if (!trailingText.isNullOrBlank()) {
            Spacer(Modifier.width(8.dp))
            Text(
                text = trailingText,
                color = if (selected || focused) VelvetMuted else VelvetFaint,
                fontSize = 11.sp,
                fontWeight = FontWeight.Medium,
                maxLines = 1,
            )
        }
    }
}

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
private fun PopoverActionRow(
    icon: ImageVector,
    label: String,
    trailingText: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val interactionSource = remember { MutableInteractionSource() }
    val focused by interactionSource.collectIsFocusedAsState()
    val shape = RoundedCornerShape(FocusCornerRadius)
    val bg by animateColorAsState(
        targetValue = if (focused) PopoverRowFocusSheen else Color.Transparent,
        animationSpec = tween(VelvetFocusDurationMs, easing = VelvetEaseOut),
        label = "popoverActionBg",
    )
    val accentAlpha by animateFloatAsState(
        targetValue = if (focused) 1f else 0f,
        animationSpec = tween(VelvetFocusDurationMs, easing = VelvetEaseOut),
        label = "popoverActionAccent",
    )
    val scale by animateFloatAsState(
        targetValue = if (focused) 1.015f else 1.0f,
        animationSpec = VelvetFocusFloatSpring,
        label = "popoverActionScale",
    )

    Box(
        modifier = modifier
            .fillMaxWidth()
            .height(36.dp)
            .clip(shape)
            .background(bg)
            .graphicsLayer {
                scaleX = scale
                scaleY = scale
            }
            .clickable(interactionSource = interactionSource, indication = null, onClick = onClick),
        contentAlignment = Alignment.CenterStart,
    ) {
        Box(
            modifier = Modifier
                .width(3.dp)
                .height(18.dp)
                .graphicsLayer { alpha = accentAlpha }
                .clip(RoundedCornerShape(PillRadius))
                .background(VelvetFg),
        )
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 12.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Image(
                imageVector = icon,
                contentDescription = null,
                modifier = Modifier.size(15.dp),
                colorFilter = ColorFilter.tint(if (focused) VelvetFg else VelvetMuted),
            )
            Spacer(Modifier.width(8.dp))
            Text(
                text = label,
                color = if (focused) VelvetFg else VelvetFg.copy(alpha = 0.88f),
                fontSize = 12.sp,
                fontWeight = if (focused) FontWeight.SemiBold else FontWeight.Medium,
                modifier = Modifier.weight(1f),
                maxLines = 1,
            )
            Text(
                text = trailingText,
                color = if (focused) VelvetFg else VelvetMuted,
                fontSize = 11.sp,
                fontWeight = FontWeight.Medium,
                maxLines = 1,
            )
        }
    }
}

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
private fun PopoverOptionRow(
    label: String,
    trailingText: String?,
    selected: Boolean,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val interactionSource = remember { MutableInteractionSource() }
    val focused by interactionSource.collectIsFocusedAsState()
    val shape = RoundedCornerShape(FocusCornerRadius)
    val bg by animateColorAsState(
        targetValue = when {
            focused -> PopoverRowFocusSheen
            selected -> PopoverRowSelectedSheen
            else -> Color.Transparent
        },
        animationSpec = tween(VelvetFocusDurationMs, easing = VelvetEaseOut),
        label = "popoverRowBg",
    )
    val accentAlpha by animateFloatAsState(
        targetValue = if (focused) 1f else 0f,
        animationSpec = tween(VelvetFocusDurationMs, easing = VelvetEaseOut),
        label = "popoverRowAccent",
    )
    val scale by animateFloatAsState(
        targetValue = if (focused) 1.015f else 1.0f,
        animationSpec = VelvetFocusFloatSpring,
        label = "popoverRowScale",
    )

    Box(
        modifier = modifier
            .fillMaxWidth()
            .clip(shape)
            .background(bg)
            .graphicsLayer {
                scaleX = scale
                scaleY = scale
            }
            .clickable(interactionSource = interactionSource, indication = null, onClick = onClick),
        contentAlignment = Alignment.CenterStart,
    ) {
        Box(
            modifier = Modifier
                .width(3.dp)
                .height(16.dp)
                .graphicsLayer { alpha = accentAlpha }
                .clip(RoundedCornerShape(PillRadius))
                .background(VelvetFg),
        )
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 10.dp, vertical = 8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Box(
                modifier = Modifier.size(15.dp),
                contentAlignment = Alignment.Center,
            ) {
                if (selected) {
                    Image(
                        imageVector = VelvetIcons.Check,
                        contentDescription = null,
                        modifier = Modifier.size(13.dp),
                        colorFilter = ColorFilter.tint(VelvetFg),
                    )
                }
            }
            Spacer(Modifier.width(7.dp))
            Text(
                text = label,
                color = if (selected || focused) VelvetFg else VelvetMuted,
                fontSize = 12.sp,
                fontWeight = if (selected || focused) FontWeight.SemiBold else FontWeight.Medium,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.weight(1f),
            )
            if (!trailingText.isNullOrBlank()) {
                Spacer(Modifier.width(6.dp))
                Text(
                    text = trailingText,
                    color = if (selected || focused) VelvetMuted else VelvetFaint,
                    fontSize = 10.sp,
                    fontWeight = FontWeight.Medium,
                    maxLines = 1,
                )
            }
        }
    }
}

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
private fun PopoverCompactButton(
    label: String,
    active: Boolean,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val interactionSource = remember { MutableInteractionSource() }
    var hasFocus by remember { mutableStateOf(false) }
    val focusedByInteraction by interactionSource.collectIsFocusedAsState()
    val focused = hasFocus || focusedByInteraction
    val shape = RoundedCornerShape(FocusCornerRadius)
    val scale by animateFloatAsState(
        targetValue = if (focused) 1.06f else 1.0f,
        animationSpec = VelvetFocusFloatSpring,
        label = "popoverCompactScale",
    )
    val bg by animateColorAsState(
        targetValue = when {
            focused -> Color(0x28FFFFFF)
            active -> PopoverRowSelectedSheen
            else -> Color.Transparent
        },
        animationSpec = tween(VelvetFocusDurationMs, easing = VelvetEaseOut),
        label = "popoverCompactBg",
    )
    val underlineAlpha by animateFloatAsState(
        targetValue = if (focused) 1f else if (active) 0.45f else 0f,
        animationSpec = tween(VelvetFocusDurationMs, easing = VelvetEaseOut),
        label = "popoverCompactUnderline",
    )
    val underlineScaleX by animateFloatAsState(
        targetValue = if (focused) 1f else if (active) 0.45f else 0.1f,
        animationSpec = tween(VelvetFocusDurationMs, easing = VelvetEaseOut),
        label = "popoverCompactUnderlineScale",
    )

    Column(
        modifier = modifier
            .clip(shape)
            .background(bg)
            .then(
                if (focused) Modifier.border(1.dp, VelvetFocusRingSoft, shape) else Modifier,
            )
            .onFocusChanged { hasFocus = it.isFocused }
            .clickable(interactionSource = interactionSource, indication = null, onClick = onClick)
            .padding(horizontal = 10.dp, vertical = 4.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Text(
            text = label,
            color = if (active || focused) VelvetFg else VelvetMuted,
            fontSize = 11.sp,
            fontWeight = if (focused || active) FontWeight.SemiBold else FontWeight.Medium,
            maxLines = 1,
            modifier = Modifier.graphicsLayer {
                scaleX = scale
                scaleY = scale
            },
        )
        Spacer(Modifier.height(2.dp))
        Box(
            modifier = Modifier
                .width(18.dp)
                .height(2.dp)
                .graphicsLayer {
                    alpha = underlineAlpha
                    scaleX = underlineScaleX
                }
                .clip(RoundedCornerShape(PillRadius))
                .background(VelvetFg),
        )
    }
}

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
private fun PopoverColorButton(
    label: String,
    colorHex: String,
    onClick: () -> Unit,
) {
    val interactionSource = remember { MutableInteractionSource() }
    val focused by interactionSource.collectIsFocusedAsState()
    val scale by animateFloatAsState(
        targetValue = if (focused) 1.05f else 1.0f,
        animationSpec = VelvetFocusFloatSpring,
        label = "popoverColorScale",
    )
    val swatchColor = remember(colorHex) {
        runCatching { Color(android.graphics.Color.parseColor(colorHex)) }.getOrDefault(Color.White)
    }
    val bg by animateColorAsState(
        targetValue = if (focused) PopoverRowFocusSheen else Color.Transparent,
        animationSpec = tween(VelvetFocusDurationMs, easing = VelvetEaseOut),
        label = "popoverColorBg",
    )
    val underlineAlpha by animateFloatAsState(
        targetValue = if (focused) 1f else 0f,
        animationSpec = tween(VelvetFocusDurationMs, easing = VelvetEaseOut),
        label = "popoverColorUnderline",
    )

    Column(
        modifier = Modifier
            .clip(RoundedCornerShape(FocusCornerRadius))
            .background(bg)
            .clickable(interactionSource = interactionSource, indication = null, onClick = onClick)
            .padding(horizontal = 9.dp, vertical = 4.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Row(
            modifier = Modifier.graphicsLayer {
                scaleX = scale
                scaleY = scale
            },
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(5.dp),
        ) {
            Box(
                modifier = Modifier
                    .size(9.dp)
                    .clip(CircleShape)
                    .background(swatchColor)
                    .border(0.75.dp, VelvetFocusRingSoft, CircleShape),
            )
            Text(
                text = label,
                color = if (focused) VelvetFg else VelvetMuted,
                fontSize = 11.sp,
                fontWeight = if (focused) FontWeight.SemiBold else FontWeight.Medium,
                maxLines = 1,
            )
        }
        Spacer(Modifier.height(2.dp))
        Box(
            modifier = Modifier
                .width(18.dp)
                .height(2.dp)
                .graphicsLayer { alpha = underlineAlpha }
                .clip(RoundedCornerShape(PillRadius))
                .background(VelvetFg),
        )
    }
}

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
private fun ExpandableSectionRow(
    label: String,
    summary: String,
    expanded: Boolean,
    onClick: () -> Unit,
) {
    val interactionSource = remember { MutableInteractionSource() }
    val focused by interactionSource.collectIsFocusedAsState()
    val shape = RoundedCornerShape(FocusCornerRadius)
    val bg by animateColorAsState(
        targetValue = if (focused) PopoverRowFocusSheen else Color.Transparent,
        animationSpec = tween(VelvetFocusDurationMs, easing = VelvetEaseOut),
        label = "expandRowBg",
    )
    val accentAlpha by animateFloatAsState(
        targetValue = if (focused) 1f else 0f,
        animationSpec = tween(VelvetFocusDurationMs, easing = VelvetEaseOut),
        label = "expandRowAccent",
    )

    Box(
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = 10.dp, vertical = 6.dp)
            .clip(shape)
            .background(bg)
            .clickable(interactionSource = interactionSource, indication = null, onClick = onClick),
        contentAlignment = Alignment.CenterStart,
    ) {
        Box(
            modifier = Modifier
                .width(3.dp)
                .height(16.dp)
                .graphicsLayer { alpha = accentAlpha }
                .clip(RoundedCornerShape(PillRadius))
                .background(VelvetFg),
        )
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 10.dp, vertical = 6.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                Image(
                    imageVector = VelvetIcons.ChevronDown,
                    contentDescription = null,
                    modifier = Modifier
                        .size(13.dp)
                        .graphicsLayer {
                            rotationZ = if (expanded) 0f else -90f
                        },
                    colorFilter = ColorFilter.tint(if (focused) VelvetFg else VelvetMuted),
                )
                Text(
                    text = label,
                    color = if (focused || expanded) VelvetFg else VelvetMuted,
                    fontSize = 12.sp,
                    fontWeight = if (focused) FontWeight.SemiBold else FontWeight.Medium,
                )
            }
            Text(
                text = summary,
                color = VelvetFaint,
                fontSize = 11.sp,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
    }
}

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
private fun OffsetStepperRow(
    label: String,
    offsetSec: Float,
    onDecrease: () -> Unit,
    onIncrease: () -> Unit,
    onReset: () -> Unit,
) {
    val formatted = when {
        kotlin.math.abs(offsetSec) < 0.05f -> "0.0s"
        offsetSec > 0f -> String.format(Locale.US, "+%.1fs", offsetSec)
        else -> String.format(Locale.US, "%.1fs", offsetSec)
    }

    Row(
        modifier = Modifier.fillMaxWidth(),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.SpaceBetween,
    ) {
        Text(
            text = label,
            color = VelvetMuted,
            fontSize = 12.sp,
        )
        Row(
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            PopoverCompactButton(label = "−0.1s", active = false, onClick = onDecrease)
            Text(
                text = formatted,
                color = VelvetFg,
                fontSize = 12.sp,
                fontWeight = FontWeight.SemiBold,
                modifier = Modifier.width(44.dp),
            )
            PopoverCompactButton(label = "+0.1s", active = false, onClick = onIncrease)
            if (kotlin.math.abs(offsetSec) >= 0.05f) {
                PopoverCompactButton(label = "Reset", active = false, onClick = onReset)
            }
        }
    }
}

fun formatSpeedLabel(speed: Float): String = when {
    kotlin.math.abs(speed - 1.0f) < 0.01f -> "1x"
    kotlin.math.abs(speed - 2.0f) < 0.01f -> "2x"
    kotlin.math.abs(speed - 0.5f) < 0.01f -> "0.5x"
    kotlin.math.abs(speed - 1.5f) < 0.01f -> "1.5x"
    else -> String.format(Locale.US, "%.2fx", speed)
}
