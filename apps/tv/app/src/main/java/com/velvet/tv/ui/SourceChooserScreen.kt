package com.velvet.tv.ui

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
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.tv.material3.ExperimentalTvMaterial3Api
import androidx.tv.material3.Text
import com.velvet.tv.model.StreamSource
import com.velvet.tv.theme.PillRadius
import com.velvet.tv.theme.VelvetActivePillFill
import com.velvet.tv.theme.VelvetElevated
import com.velvet.tv.theme.VelvetFaint
import com.velvet.tv.theme.VelvetFg
import com.velvet.tv.theme.VelvetLive
import com.velvet.tv.theme.VelvetMuted
import com.velvet.tv.theme.VelvetPureBlack
import com.velvet.tv.theme.VelvetRed
import com.velvet.tv.theme.VelvetSecondaryFill
import com.velvet.tv.theme.VelvetStar
import com.velvet.tv.theme.VelvetSurface
import com.velvet.tv.ui.components.VelvetIcons
import com.velvet.tv.ui.components.VelvetRemoteHintBar
import com.velvet.tv.ui.components.VelvetSegmentedPill

enum class SourceTier(val label: String) {
    CDN("CDN"),
    Debrid("Debrid"),
    P2P("P2P"),
}

fun classifySourceTier(source: StreamSource): SourceTier {
    val provider = source.provider.lowercase()
    return when {
        provider.contains("cdn") || provider.contains("http") || provider.contains("direct") -> SourceTier.CDN
        provider.contains("debrid") || provider.contains("rd") || provider.contains("real-debrid") ||
            provider.contains("alldebrid") || provider.contains("torbox") || provider.contains("premiumize") -> SourceTier.Debrid
        source.isBrowserFriendly && source.seeders == 0 -> SourceTier.CDN
        else -> SourceTier.P2P
    }
}

private fun qualityRank(quality: String): Int = when (quality.uppercase()) {
    "4K", "2160P" -> 5
    "1440P", "2K", "QHD" -> 4
    "1080P", "FHD" -> 3
    "720P", "HD" -> 2
    else -> 1
}

private fun tierRank(tier: SourceTier): Int = when (tier) {
    SourceTier.CDN -> 3
    SourceTier.Debrid -> 2
    SourceTier.P2P -> 1
}

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
fun SourceChooserScreen(
    title: String,
    sources: List<StreamSource>,
    activeSourceId: String? = null,
    onSelectSource: (StreamSource) -> Unit,
    onBack: () -> Unit,
    subtitle: String? = null,
) {
    var selectedFilterIdx by remember { mutableIntStateOf(0) }
    val filterTabs = remember { listOf("All", "CDN", "Debrid", "P2P") }
    val firstItemFocus = remember { FocusRequester() }

    val rankedSources = remember(sources, selectedFilterIdx) {
        val sorted = sources.sortedWith(
            compareByDescending<StreamSource> { qualityRank(it.quality) }
                .thenByDescending { it.score }
                .thenByDescending { tierRank(classifySourceTier(it)) }
                .thenByDescending { it.seeders }
        )
        when (selectedFilterIdx) {
            1 -> sorted.filter { classifySourceTier(it) == SourceTier.CDN }
            2 -> sorted.filter { classifySourceTier(it) == SourceTier.Debrid }
            3 -> sorted.filter { classifySourceTier(it) == SourceTier.P2P }
            else -> sorted
        }
    }

    LaunchedEffect(rankedSources.isNotEmpty()) {
        if (rankedSources.isNotEmpty()) {
            runCatching { firstItemFocus.requestFocus() }
        }
    }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .background(VelvetPureBlack)
            .onPreviewKeyEvent { event ->
                if (event.type == KeyEventType.KeyDown &&
                    (event.key == Key.Back || event.key == Key.Escape)
                ) {
                    onBack()
                    true
                } else {
                    false
                }
            }
            .padding(horizontal = 48.dp, vertical = 28.dp),
    ) {
        // Header
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(16.dp),
                modifier = Modifier.weight(1f),
            ) {
                SourceBackButton(onClick = onBack)
                Column {
                    Text(
                        text = "Sources",
                        color = VelvetFg,
                        fontSize = 26.sp,
                        fontWeight = FontWeight.Bold,
                    )
                    val meta = listOfNotNull(
                        title.takeIf { it.isNotBlank() },
                        subtitle?.takeIf { it.isNotBlank() },
                        "${rankedSources.size} streams",
                    ).joinToString(" • ")
                    Text(
                        text = meta,
                        color = VelvetMuted,
                        fontSize = 13.sp,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            }

            VelvetSegmentedPill(
                options = filterTabs,
                selectedIndex = selectedFilterIdx,
                onSelect = { selectedFilterIdx = it },
            )
        }

        Spacer(Modifier.height(20.dp))

        if (rankedSources.isEmpty()) {
            Box(
                modifier = Modifier
                    .weight(1f)
                    .fillMaxWidth(),
                contentAlignment = Alignment.Center,
            ) {
                Text(
                    text = if (sources.isEmpty()) {
                        "No streams resolved yet"
                    } else {
                        "No ${filterTabs[selectedFilterIdx]} sources available"
                    },
                    color = VelvetMuted,
                    fontSize = 15.sp,
                )
            }
        } else {
            LazyColumn(
                modifier = Modifier.weight(1f),
                verticalArrangement = Arrangement.spacedBy(8.dp),
                contentPadding = PaddingValues(vertical = 4.dp),
            ) {
                itemsIndexed(
                    items = rankedSources,
                    key = { index, item -> "${item.id}_${item.infoHash}_$index" },
                ) { index, source ->
                    val tier = classifySourceTier(source)
                    val isActive = activeSourceId != null && source.id == activeSourceId
                    SourceRow(
                        source = source,
                        tier = tier,
                        isActive = isActive,
                        onClick = { onSelectSource(source) },
                        modifier = if (index == 0) {
                            Modifier.focusRequester(firstItemFocus)
                        } else {
                            Modifier
                        },
                    )
                }
            }
        }

        Spacer(Modifier.height(8.dp))

        VelvetRemoteHintBar(
            hints = listOf(
                "↑ ↓" to "Browse streams",
                "OK" to "Play stream",
                "Back" to "Return",
            ),
        )
    }
}

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
private fun SourceRow(
    source: StreamSource,
    tier: SourceTier,
    isActive: Boolean,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val interactionSource = remember { MutableInteractionSource() }
    val focused by interactionSource.collectIsFocusedAsState()
    val shape = RoundedCornerShape(10.dp)
    val bg = when {
        focused -> VelvetActivePillFill
        isActive -> VelvetElevated
        else -> VelvetSurface
    }

    Row(
        modifier = modifier
            .fillMaxWidth()
            .clip(shape)
            .background(bg)
            .then(
                when {
                    focused -> Modifier.border(1.5.dp, VelvetFg, shape)
                    isActive -> Modifier.border(1.dp, Color(0x2EFFFFFF), shape)
                    else -> Modifier
                }
            )
            .focusable(interactionSource = interactionSource)
            .clickable(interactionSource = interactionSource, indication = null, onClick = onClick)
            .padding(horizontal = 18.dp, vertical = 14.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(16.dp),
    ) {
        // Quality badge (clean monochrome pill)
        Box(
            modifier = Modifier
                .width(64.dp)
                .clip(RoundedCornerShape(6.dp))
                .background(if (focused) Color(0x28FFFFFF) else VelvetSecondaryFill)
                .padding(vertical = 6.dp),
            contentAlignment = Alignment.Center,
        ) {
            Text(
                text = source.quality.uppercase(),
                color = VelvetFg,
                fontSize = 12.sp,
                fontWeight = FontWeight.Bold,
                maxLines = 1,
            )
        }

        // Title / filename + technical metadata chips
        Column(modifier = Modifier.weight(1f)) {
            Text(
                text = source.filename?.takeIf { it.isNotBlank() } ?: source.title,
                color = VelvetFg,
                fontSize = 14.sp,
                fontWeight = if (focused || isActive) FontWeight.SemiBold else FontWeight.Medium,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            Spacer(Modifier.height(4.dp))
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                TierTag(tier = tier)
                Text(
                    text = source.provider,
                    color = VelvetMuted,
                    fontSize = 11.sp,
                    maxLines = 1,
                )
                source.hdr?.takeIf { it.isNotBlank() }?.let { hdr ->
                    MetaChip(text = hdr, textColor = VelvetStar)
                }
                source.codec?.takeIf { it.isNotBlank() }?.let { codec ->
                    MetaChip(text = codec, textColor = VelvetMuted)
                }
                source.audio?.takeIf { it.isNotBlank() }?.let { audio ->
                    MetaChip(text = audio, textColor = VelvetMuted)
                }
            }
        }

        // Right metadata: size, seeders, active checkmark
        Column(horizontalAlignment = Alignment.End) {
            source.sizeLabel?.takeIf { it.isNotBlank() }?.let { size ->
                Text(
                    text = size,
                    color = VelvetFg,
                    fontSize = 13.sp,
                    fontWeight = FontWeight.SemiBold,
                    maxLines = 1,
                )
            }
            if (tier == SourceTier.P2P) {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(5.dp),
                ) {
                    Box(
                        modifier = Modifier
                            .size(6.dp)
                            .clip(CircleShape)
                            .background(if (source.seeders >= 10) VelvetLive else VelvetFaint),
                    )
                    Text(
                        text = "${source.seeders} seeders",
                        color = VelvetMuted,
                        fontSize = 11.sp,
                    )
                }
            } else {
                Text(
                    text = "Direct",
                    color = VelvetLive,
                    fontSize = 11.sp,
                )
            }
        }

        Box(
            modifier = Modifier.size(20.dp),
            contentAlignment = Alignment.Center,
        ) {
            if (isActive) {
                Image(
                    imageVector = VelvetIcons.Check,
                    contentDescription = "Active stream",
                    modifier = Modifier.size(16.dp),
                    colorFilter = ColorFilter.tint(VelvetRed),
                )
            }
        }
    }
}

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
private fun TierTag(tier: SourceTier) {
    val dotColor = when (tier) {
        SourceTier.CDN -> VelvetLive
        SourceTier.Debrid -> VelvetFg
        SourceTier.P2P -> VelvetMuted
    }
    Row(
        modifier = Modifier
            .clip(RoundedCornerShape(PillRadius))
            .background(Color(0x18FFFFFF))
            .padding(horizontal = 7.dp, vertical = 2.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        Box(
            modifier = Modifier
                .size(5.dp)
                .clip(CircleShape)
                .background(dotColor),
        )
        Text(
            text = tier.label,
            color = VelvetFg,
            fontSize = 10.sp,
            fontWeight = FontWeight.SemiBold,
        )
    }
}

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
private fun MetaChip(
    text: String,
    textColor: Color,
) {
    Box(
        modifier = Modifier
            .clip(RoundedCornerShape(4.dp))
            .background(Color(0x12FFFFFF))
            .padding(horizontal = 6.dp, vertical = 2.dp),
    ) {
        Text(
            text = text,
            color = textColor,
            fontSize = 10.sp,
            fontWeight = FontWeight.Medium,
            maxLines = 1,
        )
    }
}

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
private fun SourceBackButton(onClick: () -> Unit) {
    val interactionSource = remember { MutableInteractionSource() }
    val focused by interactionSource.collectIsFocusedAsState()

    Box(
        modifier = Modifier
            .size(38.dp)
            .clip(CircleShape)
            .background(if (focused) Color(0x33FFFFFF) else VelvetSecondaryFill)
            .then(
                if (focused) Modifier.border(1.5.dp, VelvetFg, CircleShape) else Modifier
            )
            .focusable(interactionSource = interactionSource)
            .clickable(interactionSource = interactionSource, indication = null, onClick = onClick),
        contentAlignment = Alignment.Center,
    ) {
        Image(
            imageVector = VelvetIcons.ArrowLeft,
            contentDescription = "Back",
            modifier = Modifier.size(18.dp),
            colorFilter = ColorFilter.tint(VelvetFg),
        )
    }
}
