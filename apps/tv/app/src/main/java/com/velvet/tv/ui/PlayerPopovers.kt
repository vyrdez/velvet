package com.velvet.tv.ui

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.tween
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkVertically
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
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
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
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.tv.material3.ExperimentalTvMaterial3Api
import androidx.tv.material3.Text
import com.velvet.tv.model.AudioTrackOption
import com.velvet.tv.model.SubtitleTrackOption
import com.velvet.tv.model.SubtitleVariant
import com.velvet.tv.theme.PillRadius
import com.velvet.tv.theme.VelvetActivePillFill
import com.velvet.tv.theme.VelvetEaseOut
import com.velvet.tv.theme.VelvetFaint
import com.velvet.tv.theme.VelvetFg
import com.velvet.tv.theme.VelvetFocusDurationMs
import com.velvet.tv.theme.VelvetFocusPillFill
import com.velvet.tv.theme.VelvetFocusRing
import com.velvet.tv.theme.VelvetGlassBorder
import com.velvet.tv.theme.VelvetMuted
import com.velvet.tv.theme.VelvetSecondaryFill
import com.velvet.tv.ui.components.VelvetFrostedPopover
import com.velvet.tv.ui.components.VelvetIcons
import com.velvet.tv.ui.components.VelvetSlidingPillHighlight
import java.util.Locale

enum class PlayerPopover {
    None,
    AudioSubtitles,
    VideoQuality,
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
    QualityOption(key = "1080p", label = "1080p", badge = "HEVC"),
    QualityOption(key = "720p", label = "720p", badge = "HD"),
)

private val QualityRowHeight = 40.dp
private val QualityRowGap = 4.dp
private val DividerHairline = Color(0x14FFFFFF)

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
fun AudioSubtitlesPopover(
    audioTracks: List<AudioTrackOption>,
    subtitleTracks: List<SubtitleTrackOption>,
    variants: List<SubtitleVariant>,
    subtitleOffsetSec: Float,
    audioOffsetSec: Float,
    onSelectAudio: (AudioTrackOption) -> Unit,
    onSelectSubtitle: (SubtitleTrackOption) -> Unit,
    onSelectVariant: (SubtitleVariant) -> Unit,
    onAdjustSubtitleOffset: (Float) -> Unit,
    onAdjustAudioOffset: (Float) -> Unit,
    modifier: Modifier = Modifier,
) {
    var showVariants by remember { mutableStateOf(false) }
    var showTiming by remember { mutableStateOf(false) }
    val firstFocusRequester = remember { FocusRequester() }

    LaunchedEffect(Unit) {
        runCatching { firstFocusRequester.requestFocus() }
    }

    VelvetFrostedPopover(
        blurDp = 24.dp,
        modifier = modifier.width(508.dp),
    ) {
        Column(modifier = Modifier.fillMaxWidth()) {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 20.dp, vertical = 18.dp),
            ) {
                // Audio column
                Column(
                    modifier = Modifier
                        .weight(1f)
                        .padding(end = 16.dp),
                    verticalArrangement = Arrangement.spacedBy(4.dp),
                ) {
                    Text(
                        text = "Audio",
                        color = VelvetFg,
                        fontSize = 14.sp,
                        fontWeight = FontWeight.SemiBold,
                        modifier = Modifier.padding(bottom = 8.dp, start = 10.dp),
                    )
                    Column(
                        modifier = Modifier
                            .fillMaxWidth()
                            .heightIn(max = 220.dp)
                            .verticalScroll(rememberScrollState()),
                        verticalArrangement = Arrangement.spacedBy(2.dp),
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
                        .height(190.dp)
                        .background(DividerHairline),
                )

                // Subtitles column
                Column(
                    modifier = Modifier
                        .weight(1f)
                        .padding(start = 16.dp),
                    verticalArrangement = Arrangement.spacedBy(4.dp),
                ) {
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(bottom = 6.dp, start = 10.dp),
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Text(
                            text = "Subtitles",
                            color = VelvetFg,
                            fontSize = 14.sp,
                            fontWeight = FontWeight.SemiBold,
                        )
                        if (variants.isNotEmpty()) {
                            PopoverMiniPill(
                                label = "Variants",
                                active = showVariants,
                                onClick = { showVariants = !showVariants },
                            )
                        }
                    }

                    Column(
                        modifier = Modifier
                            .fillMaxWidth()
                            .heightIn(max = 220.dp)
                            .verticalScroll(rememberScrollState()),
                        verticalArrangement = Arrangement.spacedBy(2.dp),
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
                            enter = expandVertically(tween(160, easing = VelvetEaseOut)) + fadeIn(tween(120)),
                            exit = shrinkVertically(tween(120, easing = VelvetEaseOut)) + fadeOut(tween(100)),
                        ) {
                            Column(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .padding(top = 8.dp),
                                verticalArrangement = Arrangement.spacedBy(2.dp),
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
                                    fontSize = 11.sp,
                                    fontWeight = FontWeight.Medium,
                                    modifier = Modifier.padding(top = 6.dp, bottom = 2.dp, start = 10.dp),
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

            // Bottom hairline + expandable Timing & Audio sync section
            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .height(1.dp)
                    .background(DividerHairline),
            )

            TimingHeaderRow(
                expanded = showTiming,
                onClick = { showTiming = !showTiming },
            )

            AnimatedVisibility(
                visible = showTiming,
                enter = expandVertically(tween(160, easing = VelvetEaseOut)) + fadeIn(tween(120)),
                exit = shrinkVertically(tween(120, easing = VelvetEaseOut)) + fadeOut(tween(100)),
            ) {
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(start = 20.dp, end = 20.dp, bottom = 14.dp),
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    OffsetStepperRow(
                        label = "Subtitle delay",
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
    onSelectQuality: (QualityOption) -> Unit,
    onOpenSourceChooser: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val firstFocusRequester = remember { FocusRequester() }
    val selectedIdx = options.indexOfFirst { it.key.equals(selectedKey, ignoreCase = true) }.coerceAtLeast(0)
    var focusedIdx by remember { mutableIntStateOf(-1) }
    val highlightIdx = if (focusedIdx in options.indices) focusedIdx else selectedIdx

    LaunchedEffect(Unit) {
        runCatching { firstFocusRequester.requestFocus() }
    }

    VelvetFrostedPopover(
        blurDp = 24.dp,
        modifier = modifier.width(292.dp),
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 16.dp, vertical = 16.dp),
        ) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Column(modifier = Modifier.weight(1f)) {
                    Text(
                        text = "Video Quality",
                        color = VelvetFg,
                        fontSize = 14.sp,
                        fontWeight = FontWeight.SemiBold,
                    )
                    Spacer(Modifier.height(2.dp))
                    Text(
                        text = "Switch resolution or source",
                        color = VelvetMuted,
                        fontSize = 11.sp,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
                Spacer(Modifier.width(10.dp))
                PopoverCircleIconButton(
                    icon = VelvetIcons.ArrowRight,
                    contentDescription = "Open Source Chooser",
                    onClick = onOpenSourceChooser,
                )
            }

            Spacer(Modifier.height(12.dp))

            // Smooth sliding white pill highlight behind focused/selected quality row
            Box(modifier = Modifier.fillMaxWidth()) {
                VelvetSlidingPillHighlight(
                    targetOffsetY = (QualityRowHeight + QualityRowGap) * highlightIdx,
                    itemHeight = QualityRowHeight,
                    cornerRadius = 10.dp,
                    color = if (focusedIdx >= 0) VelvetFocusPillFill else VelvetActivePillFill,
                    borderColor = if (focusedIdx >= 0) VelvetGlassBorder else Color.Transparent,
                    modifier = Modifier.fillMaxWidth(),
                )
                Column(verticalArrangement = Arrangement.spacedBy(QualityRowGap)) {
                    options.forEachIndexed { idx, opt ->
                        val badgeText = if (opt.key == "auto" && activeStreamBadge.isNotBlank()) {
                            activeStreamBadge
                        } else {
                            opt.badge
                        }
                        val isSelected = opt.key.equals(selectedKey, ignoreCase = true)
                        SlidingQualityRow(
                            label = opt.label,
                            trailingText = badgeText,
                            selected = isSelected,
                            focused = focusedIdx == idx,
                            onFocusChanged = { hasFocus ->
                                if (hasFocus) focusedIdx = idx
                                else if (focusedIdx == idx) focusedIdx = -1
                            },
                            onClick = { onSelectQuality(opt) },
                            modifier = if (idx == 0) {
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
private fun SlidingQualityRow(
    label: String,
    trailingText: String?,
    selected: Boolean,
    focused: Boolean,
    onFocusChanged: (Boolean) -> Unit,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val interactionSource = remember { MutableInteractionSource() }
    Row(
        modifier = modifier
            .fillMaxWidth()
            .height(QualityRowHeight)
            .clip(RoundedCornerShape(10.dp))
            .onFocusChanged { onFocusChanged(it.isFocused) }
            .focusable(interactionSource = interactionSource)
            .clickable(interactionSource = interactionSource, indication = null, onClick = onClick)
            .padding(horizontal = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(
            modifier = Modifier.size(16.dp),
            contentAlignment = Alignment.Center,
        ) {
            if (selected) {
                Image(
                    imageVector = VelvetIcons.Check,
                    contentDescription = null,
                    modifier = Modifier.size(14.dp),
                    colorFilter = ColorFilter.tint(VelvetFg),
                )
            }
        }
        Spacer(Modifier.width(8.dp))
        Text(
            text = label,
            color = if (selected || focused) VelvetFg else VelvetMuted,
            fontSize = 13.sp,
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
private fun PopoverOptionRow(
    label: String,
    trailingText: String?,
    selected: Boolean,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val interactionSource = remember { MutableInteractionSource() }
    val focused by interactionSource.collectIsFocusedAsState()
    val shape = RoundedCornerShape(10.dp)
    val bg by animateColorAsState(
        targetValue = when {
            focused -> VelvetFocusPillFill
            selected -> VelvetActivePillFill
            else -> Color.Transparent
        },
        animationSpec = tween(VelvetFocusDurationMs, easing = VelvetEaseOut),
        label = "popoverRowBg",
    )

    Row(
        modifier = modifier
            .fillMaxWidth()
            .clip(shape)
            .background(bg)
            .then(
                if (focused) Modifier.border(1.dp, VelvetGlassBorder, shape) else Modifier,
            )
            .focusable(interactionSource = interactionSource)
            .clickable(interactionSource = interactionSource, indication = null, onClick = onClick)
            .padding(horizontal = 10.dp, vertical = 9.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(
            modifier = Modifier.size(16.dp),
            contentAlignment = Alignment.Center,
        ) {
            if (selected) {
                Image(
                    imageVector = VelvetIcons.Check,
                    contentDescription = null,
                    modifier = Modifier.size(14.dp),
                    colorFilter = ColorFilter.tint(VelvetFg),
                )
            }
        }
        Spacer(Modifier.width(8.dp))
        Text(
            text = label,
            color = if (selected || focused) VelvetFg else VelvetMuted,
            fontSize = 13.sp,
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
private fun PopoverMiniPill(
    label: String,
    active: Boolean,
    onClick: () -> Unit,
) {
    val interactionSource = remember { MutableInteractionSource() }
    val focused by interactionSource.collectIsFocusedAsState()
    val shape = RoundedCornerShape(PillRadius)
    val bg by animateColorAsState(
        targetValue = when {
            focused -> VelvetFocusPillFill
            active -> VelvetActivePillFill
            else -> VelvetSecondaryFill
        },
        animationSpec = tween(VelvetFocusDurationMs, easing = VelvetEaseOut),
        label = "popoverMiniPillBg",
    )

    Box(
        modifier = Modifier
            .clip(shape)
            .background(bg)
            .then(
                if (focused) Modifier.border(1.dp, VelvetFocusRing, shape) else Modifier,
            )
            .focusable(interactionSource = interactionSource)
            .clickable(interactionSource = interactionSource, indication = null, onClick = onClick)
            .padding(horizontal = 10.dp, vertical = 4.dp),
    ) {
        Text(
            text = label,
            color = if (active || focused) VelvetFg else VelvetMuted,
            fontSize = 11.sp,
            fontWeight = FontWeight.Medium,
            maxLines = 1,
        )
    }
}

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
private fun PopoverCircleIconButton(
    icon: ImageVector,
    contentDescription: String,
    onClick: () -> Unit,
) {
    val interactionSource = remember { MutableInteractionSource() }
    val focused by interactionSource.collectIsFocusedAsState()
    val bg by animateColorAsState(
        targetValue = if (focused) VelvetFocusPillFill else VelvetSecondaryFill,
        animationSpec = tween(VelvetFocusDurationMs, easing = VelvetEaseOut),
        label = "popoverCircleBg",
    )

    Box(
        modifier = Modifier
            .size(30.dp)
            .clip(CircleShape)
            .background(bg)
            .then(
                if (focused) Modifier.border(1.dp, VelvetFocusRing, CircleShape) else Modifier,
            )
            .focusable(interactionSource = interactionSource)
            .clickable(interactionSource = interactionSource, indication = null, onClick = onClick),
        contentAlignment = Alignment.Center,
    ) {
        Image(
            imageVector = icon,
            contentDescription = contentDescription,
            modifier = Modifier.size(15.dp),
            colorFilter = ColorFilter.tint(VelvetFg),
        )
    }
}

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
private fun TimingHeaderRow(
    expanded: Boolean,
    onClick: () -> Unit,
) {
    val interactionSource = remember { MutableInteractionSource() }
    val focused by interactionSource.collectIsFocusedAsState()

    Row(
        modifier = Modifier
            .fillMaxWidth()
            .background(if (focused) VelvetFocusPillFill else Color.Transparent)
            .focusable(interactionSource = interactionSource)
            .clickable(interactionSource = interactionSource, indication = null, onClick = onClick)
            .padding(horizontal = 20.dp, vertical = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Image(
            imageVector = VelvetIcons.ChevronDown,
            contentDescription = null,
            modifier = Modifier
                .size(14.dp)
                .graphicsLayer {
                    rotationZ = if (expanded) 0f else -90f
                },
            colorFilter = ColorFilter.tint(if (focused) VelvetFg else VelvetMuted),
        )
        Text(
            text = "Timing & Audio",
            color = if (focused || expanded) VelvetFg else VelvetMuted,
            fontSize = 12.sp,
            fontWeight = FontWeight.Medium,
        )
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
            PopoverMiniPill(label = "−0.1s", active = false, onClick = onDecrease)
            Text(
                text = formatted,
                color = VelvetFg,
                fontSize = 12.sp,
                fontWeight = FontWeight.SemiBold,
                modifier = Modifier.width(46.dp),
            )
            PopoverMiniPill(label = "+0.1s", active = false, onClick = onIncrease)
            if (kotlin.math.abs(offsetSec) >= 0.05f) {
                PopoverMiniPill(label = "Reset", active = false, onClick = onReset)
            }
        }
    }
}
