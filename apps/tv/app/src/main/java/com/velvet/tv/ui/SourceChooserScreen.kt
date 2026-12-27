package com.velvet.tv.ui

import android.view.KeyEvent
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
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
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.tv.material3.ExperimentalTvMaterial3Api
import androidx.tv.material3.Text
import com.velvet.tv.model.StreamSource
import com.velvet.tv.theme.FocusCornerRadius
import com.velvet.tv.theme.PillRadius
import com.velvet.tv.theme.VelvetEaseOut
import com.velvet.tv.theme.VelvetFaint
import com.velvet.tv.theme.VelvetFg
import com.velvet.tv.theme.VelvetFocusBorderWidth
import com.velvet.tv.theme.VelvetFocusDurationMs
import com.velvet.tv.theme.VelvetFocusFill
import com.velvet.tv.theme.VelvetFocusRing
import com.velvet.tv.theme.VelvetGlassChip
import com.velvet.tv.theme.VelvetGlassSubtle
import com.velvet.tv.theme.VelvetMuted
import com.velvet.tv.theme.VelvetPureBlack
import com.velvet.tv.theme.VelvetSecondaryFill
import com.velvet.tv.ui.components.VelvetArcSpinner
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
    connectingSourceId: String? = null,
    connectingMessage: String? = null,
    errorMessage: String? = null,
) {
    var selectedFilterIdx by remember { mutableIntStateOf(0) }
    val firstItemFocus = remember { FocusRequester() }

    val sortedAll = remember(sources) {
        rankSourcesForPlayback(sources, preferCdnFirst = true)
    }
    val cdnCount = remember(sortedAll) {
        sortedAll.count {
            val t = classifySourceTier(it)
            t == SourceTier.NativeCdn || t == SourceTier.CDN
        }
    }
    val debridCount = remember(sortedAll) {
        sortedAll.count { classifySourceTier(it) == SourceTier.Debrid }
    }
    val p2pCount = remember(sortedAll) {
        sortedAll.count { classifySourceTier(it) == SourceTier.P2P }
    }

    val filterTabs = remember(sortedAll.size, cdnCount, debridCount, p2pCount) {
        listOf(
            "All (${sortedAll.size})",
            "CDN ($cdnCount)",
            "Debrid ($debridCount)",
            "P2P ($p2pCount)",
        )
    }

    val rankedSources = remember(sortedAll, selectedFilterIdx) {
        when (selectedFilterIdx) {
            1 -> sortedAll.filter {
                val t = classifySourceTier(it)
                t == SourceTier.NativeCdn || t == SourceTier.CDN
            }
            2 -> sortedAll.filter { classifySourceTier(it) == SourceTier.Debrid }
            3 -> sortedAll.filter { classifySourceTier(it) == SourceTier.P2P }
            else -> sortedAll
        }
    }

    LaunchedEffect(rankedSources.isNotEmpty(), selectedFilterIdx) {
        if (rankedSources.isNotEmpty()) {
            withFrameNanos { }
            runCatching { firstItemFocus.requestFocus() }
        }
    }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .background(VelvetPureBlack)
            .onPreviewKeyEvent { event ->
                val native = event.nativeKeyEvent
                if (native.action == KeyEvent.ACTION_DOWN &&
                    (native.keyCode == KeyEvent.KEYCODE_BACK ||
                        native.keyCode == KeyEvent.KEYCODE_ESCAPE ||
                        native.keyCode == KeyEvent.KEYCODE_DEL)
                ) {
                    onBack()
                    true
                } else {
                    false
                }
            }
            // Overscan-safe margins tuned for 1920x1080 @ 320dpi (960x540dp)
            .padding(horizontal = 36.dp, vertical = 22.dp),
    ) {
        // Header
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(14.dp),
                modifier = Modifier.weight(1f),
            ) {
                SourceBackButton(onClick = onBack)
                Column {
                    Text(
                        text = "Sources",
                        color = VelvetFg,
                        fontSize = 22.sp,
                        fontWeight = FontWeight.Bold,
                    )
                    val meta = remember(title, subtitle, rankedSources.size) {
                        buildSourceHeaderMeta(
                            title = title,
                            subtitle = subtitle,
                            streamCount = rankedSources.size,
                        )
                    }
                    Text(
                        text = meta,
                        color = VelvetMuted,
                        fontSize = 12.sp,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            }

            Spacer(Modifier.width(12.dp))

            VelvetSegmentedPill(
                options = filterTabs,
                selectedIndex = selectedFilterIdx,
                onSelect = { selectedFilterIdx = it },
            )
        }

        Spacer(Modifier.height(16.dp))

        val isConnecting = connectingSourceId != null
        val derivedConnectingMsg = remember(connectingSourceId, connectingMessage, sortedAll) {
            if (!connectingMessage.isNullOrBlank()) {
                connectingMessage
            } else {
                val target = sortedAll.firstOrNull { it.id == connectingSourceId }
                if (target != null) {
                    val provider = target.httpBackendName?.takeIf { it.isNotBlank() } ?: target.provider
                    val tier = classifySourceTier(target).label
                    "Connecting to $provider (${target.quality.uppercase()} · $tier)…"
                } else {
                    "Connecting…"
                }
            }
        }

        AnimatedVisibility(
            visible = isConnecting,
            enter = fadeIn(tween(150, easing = VelvetEaseOut)),
            exit = fadeOut(tween(120)),
        ) {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(bottom = 10.dp)
                    .clip(RoundedCornerShape(FocusCornerRadius))
                    .background(Color(0x22FFFFFF))
                    .border(1.dp, Color(0x38FFFFFF), RoundedCornerShape(FocusCornerRadius))
                    .padding(horizontal = 14.dp, vertical = 10.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                VelvetArcSpinner(size = 15.dp, strokeWidth = 1.8.dp, color = VelvetFg)
                Text(
                    text = derivedConnectingMsg,
                    color = VelvetFg,
                    fontSize = 12.sp,
                    fontWeight = FontWeight.Medium,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f),
                )
                Text(
                    text = "Back to cancel",
                    color = VelvetMuted,
                    fontSize = 11.sp,
                    maxLines = 1,
                )
            }
        }

        AnimatedVisibility(
            visible = !isConnecting && !errorMessage.isNullOrBlank(),
            enter = fadeIn(tween(150, easing = VelvetEaseOut)),
            exit = fadeOut(tween(120)),
        ) {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(bottom = 10.dp)
                    .clip(RoundedCornerShape(FocusCornerRadius))
                    .background(Color(0x26FF5A5F))
                    .border(1.dp, Color(0x4DFF5A5F), RoundedCornerShape(FocusCornerRadius))
                    .padding(horizontal = 14.dp, vertical = 10.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                Text(
                    text = errorMessage.orEmpty(),
                    color = VelvetFg,
                    fontSize = 12.sp,
                    fontWeight = FontWeight.Medium,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }

        if (rankedSources.isEmpty()) {
            Box(
                modifier = Modifier
                    .weight(1f)
                    .fillMaxWidth(),
                contentAlignment = Alignment.Center,
            ) {
                val filterName = when (selectedFilterIdx) {
                    1 -> "CDN"
                    2 -> "Debrid"
                    3 -> "P2P"
                    else -> ""
                }
                Text(
                    text = if (sources.isEmpty()) {
                        "No streams resolved yet"
                    } else {
                        "No $filterName sources available"
                    },
                    color = VelvetMuted,
                    fontSize = 14.sp,
                )
            }
        } else {
            LazyColumn(
                modifier = Modifier.weight(1f),
                verticalArrangement = Arrangement.spacedBy(6.dp),
                contentPadding = PaddingValues(top = 2.dp, bottom = 14.dp),
            ) {
                itemsIndexed(
                    items = rankedSources,
                    key = { index, item -> "${item.id}_${item.infoHash}_$index" },
                ) { index, source ->
                    val tier = classifySourceTier(source)
                    val isActive = activeSourceId != null && source.id == activeSourceId
                    val isRowConnecting = connectingSourceId != null && source.id == connectingSourceId
                    SourceRow(
                        source = source,
                        tier = tier,
                        isActive = isActive,
                        isConnecting = isRowConnecting,
                        selectionBlocked = isConnecting,
                        onClick = {
                            if (!isConnecting) onSelectSource(source)
                        },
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
    isConnecting: Boolean = false,
    selectionBlocked: Boolean = false,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val interactionSource = remember { MutableInteractionSource() }
    val focused by interactionSource.collectIsFocusedAsState()
    val shape = RoundedCornerShape(FocusCornerRadius)
    val bg by animateColorAsState(
        targetValue = when {
            isConnecting -> VelvetFocusFill
            focused -> VelvetFocusFill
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
                if (focused || isConnecting) Modifier.border(VelvetFocusBorderWidth, VelvetFocusRing, shape) else Modifier,
            )
            .clickable(interactionSource = interactionSource, indication = null) {
                if (!selectionBlocked) onClick()
            }
            .padding(horizontal = 16.dp, vertical = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        // Quality badge (clean borderless monochrome tag)
        Box(
            modifier = Modifier
                .width(58.dp)
                .clip(RoundedCornerShape(7.dp))
                .background(if (focused) Color(0x2BFFFFFF) else VelvetGlassChip)
                .padding(vertical = 5.dp),
            contentAlignment = Alignment.Center,
        ) {
            Text(
                text = source.quality.uppercase(),
                color = VelvetFg,
                fontSize = 11.sp,
                fontWeight = FontWeight.Bold,
                maxLines = 1,
            )
        }

        // Title / filename + clean monochrome metadata
        Column(modifier = Modifier.weight(1f)) {
            Text(
                text = source.filename?.takeIf { it.isNotBlank() } ?: source.title,
                color = VelvetFg,
                fontSize = 13.sp,
                fontWeight = if (focused || isActive) FontWeight.SemiBold else FontWeight.Medium,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            Spacer(Modifier.height(3.dp))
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

        // Right metadata: size & peers/direct status (or inline connecting status)
        if (isConnecting) {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                VelvetArcSpinner(size = 15.dp, strokeWidth = 1.8.dp, color = VelvetFg)
                Text(
                    text = "Connecting…",
                    color = VelvetFg,
                    fontSize = 12.sp,
                    fontWeight = FontWeight.SemiBold,
                    maxLines = 1,
                )
            }
        } else {
            Column(horizontalAlignment = Alignment.End) {
                source.sizeLabel?.takeIf { it.isNotBlank() }?.let { size ->
                    Text(
                        text = size,
                        color = VelvetFg,
                        fontSize = 12.sp,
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
                        modifier = Modifier.size(14.dp),
                        colorFilter = ColorFilter.tint(VelvetFg),
                    )
                }
            }
        }
    }
}

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
private fun TierTag(tier: SourceTier) {
    val bg = when (tier) {
        SourceTier.NativeCdn -> Color(0x28FFFFFF)
        SourceTier.CDN -> Color(0x20FFFFFF)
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

private val EpisodeTagRegex = Regex("""^S0*(\d+)\s*[:xX\s]?\s*E0*(\d+)$""", RegexOption.IGNORE_CASE)

private fun buildSourceHeaderMeta(
    title: String,
    subtitle: String?,
    streamCount: Int,
): String {
    val rawSegments = listOfNotNull(title, subtitle)
        .flatMap { it.split("·", "•", "|") }
        .map { it.trim() }
        .filter { it.isNotBlank() }

    val seenLower = HashSet<String>()
    val seenEpisodes = HashSet<Pair<Int, Int>>()
    val deduped = mutableListOf<String>()

    for (seg in rawSegments) {
        val epMatch = EpisodeTagRegex.matchEntire(seg)
        if (epMatch != null) {
            val s = epMatch.groupValues[1].toIntOrNull()
            val e = epMatch.groupValues[2].toIntOrNull()
            if (s != null && e != null) {
                if (seenEpisodes.add(s to e)) {
                    deduped += String.format(java.util.Locale.US, "S%02dE%02d", s, e)
                }
                continue
            }
        }
        val key = seg.lowercase(java.util.Locale.US)
        if (seenLower.add(key)) {
            deduped += seg
        }
    }
    deduped += "$streamCount streams"
    return deduped.joinToString(" · ")
}

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
private fun SourceBackButton(onClick: () -> Unit) {
    val interactionSource = remember { MutableInteractionSource() }
    val focused by interactionSource.collectIsFocusedAsState()
    val shape = RoundedCornerShape(FocusCornerRadius)
    val bg by animateColorAsState(
        targetValue = if (focused) VelvetFocusFill else VelvetSecondaryFill,
        animationSpec = tween(VelvetFocusDurationMs, easing = VelvetEaseOut),
        label = "sourceBackBg",
    )

    Box(
        modifier = Modifier
            .size(36.dp)
            .clip(shape)
            .background(bg)
            .then(
                if (focused) Modifier.border(VelvetFocusBorderWidth, VelvetFocusRing, shape) else Modifier,
            )
            .clickable(interactionSource = interactionSource, indication = null, onClick = onClick),
        contentAlignment = Alignment.Center,
    ) {
        Image(
            imageVector = VelvetIcons.ArrowLeft,
            contentDescription = "Back",
            modifier = Modifier.size(17.dp),
            colorFilter = ColorFilter.tint(VelvetFg),
        )
    }
}
