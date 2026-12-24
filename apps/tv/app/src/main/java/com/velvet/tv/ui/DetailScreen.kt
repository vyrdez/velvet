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
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.tv.foundation.lazy.list.TvLazyColumn
import androidx.tv.foundation.lazy.list.TvLazyRow
import androidx.tv.foundation.lazy.list.items
import androidx.tv.material3.ExperimentalTvMaterial3Api
import androidx.tv.material3.Text
import coil.compose.AsyncImage
import com.velvet.tv.data.VelvetCoreBridge
import com.velvet.tv.model.ActiveStreamInfo
import com.velvet.tv.model.ContextMenuTarget
import com.velvet.tv.model.EpisodeItem
import com.velvet.tv.model.MediaDetail
import com.velvet.tv.model.MediaItem
import com.velvet.tv.model.StreamSource
import com.velvet.tv.theme.CardRadius
import com.velvet.tv.theme.VelvetFaint
import com.velvet.tv.theme.VelvetFg
import com.velvet.tv.theme.VelvetMuted
import com.velvet.tv.theme.VelvetPureBlack
import com.velvet.tv.theme.VelvetRed
import com.velvet.tv.ui.components.VelvetFrostedPopover
import com.velvet.tv.ui.components.VelvetIcons
import com.velvet.tv.ui.components.VelvetMediaCard
import com.velvet.tv.ui.components.VelvetPrimaryPill
import com.velvet.tv.ui.components.VelvetRemoteHintBar
import com.velvet.tv.ui.components.VelvetSecondaryPill
import com.velvet.tv.ui.components.tvLongPressClickable
import kotlinx.coroutines.launch
import java.util.Locale

private enum class DetailTab(val label: String) {
    Episodes("Episodes"),
    MoreLikeThis("More Like This"),
}

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
fun DetailScreen(
    bridge: VelvetCoreBridge,
    mediaType: String,
    mediaId: Long,
    onBack: () -> Unit,
    onPlayStream: (title: String, source: StreamSource, activeInfo: ActiveStreamInfo) -> Unit,
    inMyList: Boolean = false,
    resumeSeason: Int? = null,
    resumeEpisode: Int? = null,
    resumeProgressFraction: Float = 0f,
    onToggleMyList: ((MediaItem) -> Unit)? = null,
    onOpenSources: ((title: String, sources: List<StreamSource>, season: Int?, episode: Int?) -> Unit)? = null,
    onOpenDetail: ((MediaItem) -> Unit)? = null,
    onContextMenu: ((ContextMenuTarget) -> Unit)? = null,
) {
    val scope = rememberCoroutineScope()
    var detail by remember { mutableStateOf<MediaDetail?>(null) }
    var selectedSeason by remember { mutableIntStateOf(resumeSeason ?: 1) }
    var episodes by remember { mutableStateOf<List<EpisodeItem>>(emptyList()) }
    var selectedEpisode by remember { mutableIntStateOf(resumeEpisode ?: 1) }
    var streams by remember { mutableStateOf<List<StreamSource>>(emptyList()) }
    var loadingStreams by remember { mutableStateOf(false) }
    var startingStream by remember { mutableStateOf(false) }
    var statusMessage by remember { mutableStateOf<String?>(null) }
    var activeTab by remember { mutableStateOf(if (mediaType == "tv") DetailTab.Episodes else DetailTab.MoreLikeThis) }
    var showSeasonMenu by remember { mutableStateOf(false) }

    val primaryCtaFocus = remember { FocusRequester() }

    LaunchedEffect(mediaType, mediaId) {
        statusMessage = null
        runCatching { bridge.getMediaDetail(mediaType, mediaId) }
            .onSuccess { loaded ->
                detail = loaded
                activeTab = if (loaded.mediaType == "tv") DetailTab.Episodes else DetailTab.MoreLikeThis
                if (loaded.seasons.isNotEmpty()) {
                    val targetSeason = resumeSeason?.takeIf { s -> loaded.seasons.any { it.seasonNumber == s } }
                    selectedSeason = targetSeason ?: loaded.seasons.first().seasonNumber
                }
            }
            .onFailure { statusMessage = it.message ?: "Failed to load details" }
    }

    LaunchedEffect(detail?.id, selectedSeason) {
        val current = detail ?: return@LaunchedEffect
        if (current.mediaType == "tv") {
            runCatching { bridge.getSeasonEpisodes(current.id, selectedSeason) }
                .onSuccess { eps ->
                    episodes = eps
                    val targetEp = resumeEpisode?.takeIf { e -> selectedSeason == resumeSeason && eps.any { it.episodeNumber == e } }
                    selectedEpisode = targetEp ?: eps.firstOrNull()?.episodeNumber ?: 1
                }
        }
    }

    LaunchedEffect(detail?.imdbId, selectedSeason, selectedEpisode) {
        val current = detail ?: return@LaunchedEffect
        val imdbId = current.imdbId ?: return@LaunchedEffect
        loadingStreams = true
        runCatching {
            bridge.resolveStreams(
                mediaType = current.mediaType,
                imdbId = imdbId,
                season = if (current.mediaType == "tv") selectedSeason else null,
                episode = if (current.mediaType == "tv") selectedEpisode else null,
            )
        }.onSuccess { resolved ->
            streams = resolved
        }.onFailure { err ->
            statusMessage = err.message
        }
        loadingStreams = false
    }

    LaunchedEffect(detail != null) {
        if (detail != null) {
            runCatching { primaryCtaFocus.requestFocus() }
        }
    }

    fun detailAsMediaItem(d: MediaDetail): MediaItem = MediaItem(
        id = d.id,
        mediaType = d.mediaType,
        title = d.title,
        overview = d.overview,
        posterUrl = d.posterUrl,
        backdropUrl = d.backdropUrl,
        releaseDate = d.releaseDate,
        year = d.year,
        rating = d.rating,
        voteCount = d.voteCount,
    )

    fun launchBestOrSource(source: StreamSource, epNumber: Int? = null) {
        val current = detail ?: return
        val ep = epNumber ?: selectedEpisode
        val displayTitle = if (current.mediaType == "tv") {
            "${current.title} • S%02dE%02d".format(selectedSeason, ep)
        } else {
            current.title
        }
        scope.launch {
            startingStream = true
            statusMessage = "Starting stream..."
            runCatching { bridge.startStream(source) }
                .onSuccess { active ->
                    startingStream = false
                    statusMessage = null
                    onPlayStream(displayTitle, source, active)
                }
                .onFailure { err ->
                    startingStream = false
                    statusMessage = "Stream start failed: ${err.message}"
                }
        }
    }

    Box(
        modifier = Modifier
            .fillMaxSize()
            .background(VelvetPureBlack),
    ) {
        val current = detail
        if (current == null) {
            Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                Text(
                    text = statusMessage ?: "Loading title...",
                    color = VelvetMuted,
                    fontSize = 15.sp,
                )
            }
            return@Box
        }

        val bestStream = remember(streams) { bridge.pickBest4kHdrStream(streams) }
        val isTv = current.mediaType == "tv"

        // Full-bleed backdrop fading cleanly to pure OLED black
        AsyncImage(
            model = current.backdropUrl ?: current.posterUrl,
            contentDescription = current.title,
            contentScale = ContentScale.Crop,
            modifier = Modifier
                .fillMaxWidth()
                .height(470.dp),
        )
        Box(
            modifier = Modifier
                .fillMaxSize()
                .background(
                    Brush.horizontalGradient(
                        colorStops = arrayOf(
                            0.0f to VelvetPureBlack.copy(alpha = 0.94f),
                            0.42f to VelvetPureBlack.copy(alpha = 0.65f),
                            0.78f to Color.Transparent,
                        )
                    )
                ),
        )
        Box(
            modifier = Modifier
                .fillMaxSize()
                .background(
                    Brush.verticalGradient(
                        colorStops = arrayOf(
                            0.0f to VelvetPureBlack.copy(alpha = 0.25f),
                            0.48f to VelvetPureBlack.copy(alpha = 0.72f),
                            0.68f to VelvetPureBlack,
                            1.0f to VelvetPureBlack,
                        )
                    )
                ),
        )

        TvLazyColumn(
            modifier = Modifier.fillMaxSize(),
            contentPadding = PaddingValues(start = 52.dp, end = 48.dp, top = 36.dp, bottom = 36.dp),
            verticalArrangement = Arrangement.spacedBy(20.dp),
        ) {
            // Hero metadata block
            item(key = "hero") {
                Column(
                    modifier = Modifier.fillMaxWidth(0.62f),
                    verticalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    Text(
                        text = if (isTv) "V  SERIES" else "V  FILM",
                        color = VelvetRed,
                        fontSize = 11.sp,
                        fontWeight = FontWeight.Bold,
                        letterSpacing = 2.4.sp,
                    )

                    Text(
                        text = current.title.uppercase(Locale.US),
                        color = VelvetFg,
                        fontSize = 40.sp,
                        fontWeight = FontWeight.ExtraBold,
                        maxLines = 2,
                        overflow = TextOverflow.Ellipsis,
                    )

                    // Metadata line
                    val metaParts = buildList {
                        current.year?.let { add(it) }
                        if (isTv && current.seasons.isNotEmpty()) {
                            add("${current.seasons.size} ${if (current.seasons.size == 1) "Season" else "Seasons"}")
                        }
                        current.runtime?.takeIf { it > 0 }?.let { add("${it}m") }
                        if (current.rating > 0.0) add(String.format(Locale.US, "★ %.1f", current.rating))
                        bestStream?.quality?.let { add(it) }
                        bestStream?.hdr?.let { add(it) }
                        bestStream?.audio?.let { add(it) }
                    }
                    if (metaParts.isNotEmpty()) {
                        Text(
                            text = metaParts.joinToString("  ·  "),
                            color = VelvetMuted,
                            fontSize = 13.sp,
                            fontWeight = FontWeight.Medium,
                        )
                    }

                    Text(
                        text = current.overview,
                        color = VelvetFg.copy(alpha = 0.9f),
                        fontSize = 14.sp,
                        lineHeight = 20.sp,
                        maxLines = 3,
                        overflow = TextOverflow.Ellipsis,
                    )

                    if (current.cast.isNotEmpty()) {
                        Text(
                            text = "Starring: ${current.cast.take(4).joinToString(", ") { it.name }}",
                            color = VelvetFaint,
                            fontSize = 12.sp,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }

                    Spacer(Modifier.height(6.dp))

                    // Primary & Secondary pills (NO offline Download button on Android TV!)
                    Row(
                        horizontalArrangement = Arrangement.spacedBy(12.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        val playLabel = when {
                            startingStream -> "Buffering..."
                            isTv && resumeSeason != null && resumeEpisode != null ->
                                "Resume S$resumeSeason:E$resumeEpisode"
                            resumeProgressFraction > 0.02f -> "Resume"
                            else -> "Play"
                        }
                        VelvetPrimaryPill(
                            label = playLabel,
                            icon = VelvetIcons.Play,
                            enabled = !startingStream && (bestStream != null || loadingStreams),
                            onClick = { bestStream?.let { launchBestOrSource(it) } },
                            modifier = Modifier.focusRequester(primaryCtaFocus),
                        )

                        if (onToggleMyList != null) {
                            VelvetSecondaryPill(
                                label = if (inMyList) "My List" else "My List",
                                icon = if (inMyList) VelvetIcons.Check else VelvetIcons.MyList,
                                active = inMyList,
                                onClick = { onToggleMyList(detailAsMediaItem(current)) },
                            )
                        }

                        if (onOpenSources != null) {
                            VelvetSecondaryPill(
                                label = if (loadingStreams) "Sources..." else "Sources (${streams.size})",
                                icon = VelvetIcons.Quality,
                                onClick = {
                                    val displayTitle = if (isTv) {
                                        "${current.title} • S%02dE%02d".format(selectedSeason, selectedEpisode)
                                    } else {
                                        current.title
                                    }
                                    onOpenSources(
                                        displayTitle,
                                        streams,
                                        if (isTv) selectedSeason else null,
                                        if (isTv) selectedEpisode else null,
                                    )
                                },
                            )
                        }
                    }

                    if (!statusMessage.isNullOrBlank()) {
                        Text(
                            text = statusMessage.orEmpty(),
                            color = VelvetMuted,
                            fontSize = 12.sp,
                        )
                    }
                }
            }

            // Tabs + Season dropdown pill
            item(key = "tabs_bar") {
                Box(modifier = Modifier.fillMaxWidth()) {
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Row(horizontalArrangement = Arrangement.spacedBy(24.dp)) {
                            if (isTv) {
                                DetailTabButton(
                                    label = DetailTab.Episodes.label,
                                    selected = activeTab == DetailTab.Episodes,
                                    onClick = { activeTab = DetailTab.Episodes },
                                )
                            }
                            DetailTabButton(
                                label = DetailTab.MoreLikeThis.label,
                                selected = activeTab == DetailTab.MoreLikeThis,
                                onClick = { activeTab = DetailTab.MoreLikeThis },
                            )
                        }

                        if (isTv && current.seasons.isNotEmpty()) {
                            Box {
                                VelvetSecondaryPill(
                                    label = "Season $selectedSeason",
                                    icon = VelvetIcons.ChevronDown,
                                    onClick = { showSeasonMenu = !showSeasonMenu },
                                )
                                if (showSeasonMenu) {
                                    VelvetFrostedPopover(
                                        modifier = Modifier
                                            .align(Alignment.TopEnd)
                                            .padding(top = 46.dp)
                                            .width(164.dp),
                                    ) {
                                        Column(
                                            modifier = Modifier.padding(6.dp),
                                            verticalArrangement = Arrangement.spacedBy(2.dp),
                                        ) {
                                            current.seasons.forEach { season ->
                                                val isSelected = season.seasonNumber == selectedSeason
                                                val sInteraction = remember { MutableInteractionSource() }
                                                val sFocused by sInteraction.collectIsFocusedAsState()
                                                Row(
                                                    modifier = Modifier
                                                        .fillMaxWidth()
                                                        .clip(RoundedCornerShape(8.dp))
                                                        .background(
                                                            when {
                                                                sFocused -> Color(0x28FFFFFF)
                                                                isSelected -> Color(0x16FFFFFF)
                                                                else -> Color.Transparent
                                                            }
                                                        )
                                                        .focusable(interactionSource = sInteraction)
                                                        .clickable(
                                                            interactionSource = sInteraction,
                                                            indication = null,
                                                        ) {
                                                            selectedSeason = season.seasonNumber
                                                            showSeasonMenu = false
                                                        }
                                                        .padding(horizontal = 12.dp, vertical = 8.dp),
                                                    horizontalArrangement = Arrangement.SpaceBetween,
                                                    verticalAlignment = Alignment.CenterVertically,
                                                ) {
                                                    Text(
                                                        text = "Season ${season.seasonNumber}",
                                                        color = VelvetFg,
                                                        fontSize = 13.sp,
                                                        fontWeight = if (isSelected) FontWeight.SemiBold else FontWeight.Normal,
                                                    )
                                                    if (isSelected) {
                                                        Image(
                                                            imageVector = VelvetIcons.Check,
                                                            contentDescription = null,
                                                            colorFilter = ColorFilter.tint(VelvetRed),
                                                            modifier = Modifier.size(14.dp),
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
            }

            // Horizontal 16:9 Episodes strip OR More Like This rail
            item(key = "tab_content") {
                if (activeTab == DetailTab.Episodes && isTv) {
                    TvLazyRow(horizontalArrangement = Arrangement.spacedBy(16.dp)) {
                        items(episodes, key = { it.episodeNumber }) { ep ->
                            val epProgress = if (
                                selectedSeason == resumeSeason && ep.episodeNumber == resumeEpisode
                            ) {
                                resumeProgressFraction
                            } else {
                                0f
                            }
                            EpisodeStillCard(
                                episode = ep,
                                isSelected = ep.episodeNumber == selectedEpisode,
                                progressFraction = epProgress,
                                backdropFallback = current.backdropUrl,
                                onClick = {
                                    selectedEpisode = ep.episodeNumber
                                    bestStream?.let { launchBestOrSource(it, ep.episodeNumber) }
                                },
                                onLongClick = if (onContextMenu != null) {
                                    {
                                        onContextMenu(
                                            ContextMenuTarget(
                                                item = detailAsMediaItem(current),
                                                isContinueWatching = epProgress > 0f,
                                                season = selectedSeason,
                                                episode = ep.episodeNumber,
                                            )
                                        )
                                    }
                                } else {
                                    null
                                },
                            )
                        }
                    }
                } else {
                    TvLazyRow(horizontalArrangement = Arrangement.spacedBy(14.dp)) {
                        items(current.recommendations, key = { "${it.mediaType}-${it.id}" }) { rec ->
                            VelvetMediaCard(
                                imageUrl = rec.backdropUrl ?: rec.posterUrl,
                                title = rec.title,
                                width = 232.dp,
                                height = 130.dp,
                                onClick = { onOpenDetail?.invoke(rec) },
                                onLongClick = if (onContextMenu != null) {
                                    { onContextMenu(ContextMenuTarget(item = rec)) }
                                } else {
                                    null
                                },
                            )
                        }
                    }
                }
            }

            item(key = "remote_hint") {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.End,
                ) {
                    VelvetRemoteHintBar(
                        hints = listOf(
                            "OK" to "Play",
                            "Hold OK" to "Menu / List",
                            "Back" to "Back",
                        ),
                        modifier = Modifier.width(340.dp),
                    )
                }
            }
        }
    }
}

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
private fun DetailTabButton(
    label: String,
    selected: Boolean,
    onClick: () -> Unit,
) {
    val interactionSource = remember { MutableInteractionSource() }
    val focused by interactionSource.collectIsFocusedAsState()
    Column(
        modifier = Modifier
            .focusable(interactionSource = interactionSource)
            .clickable(interactionSource = interactionSource, indication = null, onClick = onClick)
            .padding(vertical = 4.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Text(
            text = label,
            color = if (selected || focused) VelvetFg else VelvetMuted,
            fontSize = 15.sp,
            fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Medium,
        )
        Spacer(Modifier.height(6.dp))
        Box(
            modifier = Modifier
                .width(if (selected) 56.dp else 0.dp)
                .height(2.5.dp)
                .background(if (selected) VelvetRed else Color.Transparent),
        )
    }
}

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
private fun EpisodeStillCard(
    episode: EpisodeItem,
    isSelected: Boolean,
    progressFraction: Float,
    backdropFallback: String?,
    onClick: () -> Unit,
    onLongClick: (() -> Unit)?,
) {
    val interactionSource = remember { MutableInteractionSource() }
    val focused by interactionSource.collectIsFocusedAsState()
    val shape = RoundedCornerShape(CardRadius)

    Column(
        modifier = Modifier
            .width(236.dp)
            .tvLongPressClickable(onClick = onClick, onLongClick = onLongClick)
            .focusable(interactionSource = interactionSource)
            .clickable(interactionSource = interactionSource, indication = null, onClick = onClick),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Box(
            modifier = Modifier
                .width(236.dp)
                .height(133.dp)
                .clip(shape)
                .background(Color(0xFF15151B))
                .border(
                    width = if (focused) 2.5.dp else if (isSelected) 1.5.dp else 1.dp,
                    color = when {
                        focused -> VelvetFg
                        isSelected -> Color(0x66FFFFFF)
                        else -> Color(0x1AFFFFFF)
                    },
                    shape = shape,
                ),
        ) {
            AsyncImage(
                model = episode.stillUrl ?: backdropFallback,
                contentDescription = episode.name,
                contentScale = ContentScale.Crop,
                modifier = Modifier.fillMaxSize(),
            )
            if (progressFraction > 0.01f) {
                Box(
                    modifier = Modifier
                        .align(Alignment.BottomStart)
                        .fillMaxWidth()
                        .height(3.dp)
                        .background(Color(0x55FFFFFF)),
                ) {
                    Box(
                        modifier = Modifier
                            .fillMaxWidth(progressFraction.coerceIn(0.02f, 1f))
                            .height(3.dp)
                            .background(VelvetRed),
                    )
                }
            }
        }

        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                text = "${episode.episodeNumber}. ${episode.name}",
                color = if (focused || isSelected) VelvetFg else VelvetFg.copy(alpha = 0.88f),
                fontSize = 13.sp,
                fontWeight = FontWeight.SemiBold,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.weight(1f).padding(end = 8.dp),
            )
            episode.runtime?.takeIf { it > 0 }?.let { rt ->
                Text(
                    text = "${rt}m",
                    color = VelvetFaint,
                    fontSize = 11.sp,
                )
            }
        }

        if (episode.overview.isNotBlank()) {
            Text(
                text = episode.overview,
                color = VelvetMuted,
                fontSize = 11.sp,
                lineHeight = 15.sp,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
            )
        }
    }
}
