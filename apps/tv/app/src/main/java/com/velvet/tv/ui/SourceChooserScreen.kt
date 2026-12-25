package com.velvet.tv.ui

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.tween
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
import com.velvet.tv.theme.VelvetEaseOut
import com.velvet.tv.theme.VelvetFaint
import com.velvet.tv.theme.VelvetFg
import com.velvet.tv.theme.VelvetFocusDurationMs
import com.velvet.tv.theme.VelvetFocusPillFill
import com.velvet.tv.theme.VelvetFocusRing
import com.velvet.tv.theme.VelvetGlassChip
import com.velvet.tv.theme.VelvetGlassSubtle
import com.velvet.tv.theme.VelvetMuted
import com.velvet.tv.theme.VelvetPureBlack
import com.velvet.tv.theme.VelvetSecondaryFill
import com.velvet.tv.ui.components.VelvetIcons
import com.velvet.tv.ui.components.VelvetSegmentedPill

enum class SourceTier(val label: String) {
    NativeCdn("Native CDN"),
    CDN("CDN"),
    Debrid("Debrid"),
    P2P("P2P"),
}

fun classifySourceTier(source: StreamSource): SourceTier {
    val provider = source.provider.lowercase()
    val backend = source.httpBackendName.orEmpty().lowercase()
    return when {
        provider.contains("native") || backend.contains("native") ||
            provider.contains("r2") || backend.contains("r2") -> SourceTier.NativeCdn
        source.isHttpCdn || (!source.directUrl.isNullOrBlank() && !source.isDebridCached) ||
            provider.contains("cdn") || provider.contains("http") || provider.contains("direct") ||
            provider.contains("plavio") || provider.contains("hdhub") ||
            provider.contains("moviesdrive") || provider.contains("4khdhub") ||
            provider.contains("hyper") || provider.contains("stravo") ||
            provider.contains("pixeldrain") -> SourceTier.CDN
        source.isDebridCached || provider.contains("debrid") || provider.contains("real-debrid") ||
            provider.contains("alldebrid") || provider.contains("torbox") ||
            provider.contains("premiumize") -> SourceTier.Debrid
        source.isBrowserFriendly && source.seeders == 0 -> SourceTier.CDN
        else -> SourceTier.P2P
    }
}

fun isDirectHttpSource(source: StreamSource): Boolean {
    val url = source.directUrl.orEmpty()
    return url.startsWith("http://", ignoreCase = true) ||
        url.startsWith("https://", ignoreCase = true)
}

private fun qualityRank(quality: String): Int = when (quality.uppercase()) {
    "4K", "2160P" -> 5
    "1440P", "2K", "QHD" -> 4
    "1080P", "FHD" -> 3
    "720P", "HD" -> 2
    else -> 1
}

private fun tierRank(tier: SourceTier): Int = when (tier) {
    SourceTier.NativeCdn -> 4
    SourceTier.CDN -> 3
    SourceTier.Debrid -> 2
    SourceTier.P2P -> 1
}

fun rankSourcesForPlayback(
    sources: List<StreamSource>,
    preferCdnFirst: Boolean = true,
): List<StreamSource> = if (preferCdnFirst) {
    sources.sortedWith(
        compareByDescending<StreamSource> { tierRank(classifySourceTier(it)) }
            .thenByDescending { isDirectHttpSource(it) }
            .thenByDescending { qualityRank(it.quality) }
            .thenByDescending { it.score }
            .thenByDescending { it.seeders },
    )
} else {
    sources.sortedWith(
        compareByDescending<StreamSource> { qualityRank(it.quality) }
            .thenByDescending { it.score }
            .thenByDescending { tierRank(classifySourceTier(it)) }
            .thenByDescending { it.seeders },
    )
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
        val sorted = rankSourcesForPlayback(sources, preferCdnFirst = true)
        when (selectedFilterIdx) {
            1 -> sorted.filter {
                val t = classifySourceTier(it)
                t == SourceTier.NativeCdn || t == SourceTier.CDN
            }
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
            .padding(horizontal = 48.dp, vertical = 32.dp),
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
                    ).joinToString(" · ")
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

        Spacer(Modifier.height(22.dp))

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
                verticalArrangement = Arrangement.spacedBy(6.dp),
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
    val shape = RoundedCornerShape(12.dp)
    val bg by animateColorAsState(
        targetValue = when {
            focused -> VelvetFocusPillFill
            isActive -> VelvetSecondaryFill
            else -> VelvetGlassSubtle
        },
        animationSpec = tween(VelvetFocusDurationMs, easing = VelvetEaseOut),
        label = "sourceRowBg",
    )

    Row(
        modifier = modifier
            .fillMaxWidth()
            .clip(shape)
            .background(bg)
            .then(
                if (focused) Modifier.border(1.dp, VelvetFocusRing, shape) else Modifier,
            )
            .focusable(interactionSource = interactionSource)
            .clickable(interactionSource = interactionSource, indication = null, onClick = onClick)
            .padding(horizontal = 20.dp, vertical = 14.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(18.dp),
    ) {
        // Quality badge (clean borderless monochrome pill)
        Box(
            modifier = Modifier
                .width(64.dp)
                .clip(RoundedCornerShape(8.dp))
                .background(if (focused) Color(0x28FFFFFF) else VelvetGlassChip)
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

        // Title / filename + clean monochrome metadata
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
                val origin = source.httpBackendName?.takeIf { it.isNotBlank() } ?: source.provider
                if (origin.isNotBlank()) {
                    Text(
                        text = origin,
                        color = VelvetMuted,
                        fontSize = 11.sp,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
                val specs = listOfNotNull(
                    source.hdr?.takeIf { it.isNotBlank() },
                    source.codec?.takeIf { it.isNotBlank() },
                    source.audio?.takeIf { it.isNotBlank() },
                )
                if (specs.isNotEmpty()) {
                    Text(
                        text = specs.joinToString(" · "),
                        color = VelvetFaint,
                        fontSize = 11.sp,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            }
        }

        // Right metadata: size & peers/direct status
        Column(horizontalAlignment = Alignment.End) {
            source.sizeLabel?.takeIf { it.isNotBlank() }?.let { size ->
                Text(
                    text = size,
                    color = VelvetFg,
                    fontSize = 13.sp,
                    fontWeight = FontWeight.Medium,
                    maxLines = 1,
                )
            }
            Text(
                text = if (tier == SourceTier.P2P) "${source.seeders} peers" else "Direct",
                color = VelvetMuted,
                fontSize = 11.sp,
                maxLines = 1,
            )
        }

        Box(
            modifier = Modifier.size(18.dp),
            contentAlignment = Alignment.Center,
        ) {
            if (isActive) {
                Image(
                    imageVector = VelvetIcons.Check,
                    contentDescription = "Active stream",
                    modifier = Modifier.size(15.dp),
                    colorFilter = ColorFilter.tint(VelvetFg),
                )
            }
        }
    }
}

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
private fun TierTag(tier: SourceTier) {
    val bg = when (tier) {
        SourceTier.NativeCdn -> Color(0x26FFFFFF)
        SourceTier.CDN -> Color(0x1FFFFFFF)
        SourceTier.Debrid -> Color(0x1AFFFFFF)
        SourceTier.P2P -> Color(0x12FFFFFF)
    }
    Box(
        modifier = Modifier
            .clip(RoundedCornerShape(PillRadius))
            .background(bg)
            .padding(horizontal = 8.dp, vertical = 2.dp),
    ) {
        Text(
            text = tier.label,
            color = if (tier == SourceTier.P2P) VelvetMuted else VelvetFg,
            fontSize = 10.sp,
            fontWeight = FontWeight.SemiBold,
            maxLines = 1,
        )
    }
}

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
private fun SourceBackButton(onClick: () -> Unit) {
    val interactionSource = remember { MutableInteractionSource() }
    val focused by interactionSource.collectIsFocusedAsState()
    val bg by animateColorAsState(
        targetValue = if (focused) VelvetFocusPillFill else VelvetSecondaryFill,
        animationSpec = tween(VelvetFocusDurationMs, easing = VelvetEaseOut),
        label = "sourceBackBg",
    )

    Box(
        modifier = Modifier
            .size(38.dp)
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
            imageVector = VelvetIcons.ArrowLeft,
            contentDescription = "Back",
            modifier = Modifier.size(18.dp),
            colorFilter = ColorFilter.tint(VelvetFg),
        )
    }
}
