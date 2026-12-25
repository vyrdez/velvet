package com.velvet.tv.ui

import android.net.Uri
import android.view.ViewGroup
import android.widget.FrameLayout
import androidx.annotation.OptIn
import androidx.compose.animation.core.animateFloatAsState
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
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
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
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.media3.common.MediaItem as Media3Item
import androidx.media3.common.MimeTypes
import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import androidx.media3.common.util.UnstableApi
import androidx.media3.datasource.DefaultHttpDataSource
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.exoplayer.source.DefaultMediaSourceFactory
import androidx.media3.ui.AspectRatioFrameLayout
import androidx.media3.ui.PlayerView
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
import com.velvet.tv.theme.VelvetEaseOut
import com.velvet.tv.theme.VelvetElevated
import com.velvet.tv.theme.VelvetFaint
import com.velvet.tv.theme.VelvetFg
import com.velvet.tv.theme.VelvetFocusDurationMs
import com.velvet.tv.theme.VelvetFocusPillFill
import com.velvet.tv.theme.VelvetFocusRing
import com.velvet.tv.theme.VelvetMuted
import com.velvet.tv.theme.VelvetPureBlack
import com.velvet.tv.theme.VelvetRed
import com.velvet.tv.theme.VelvetStar
import com.velvet.tv.ui.components.VelvetFrostedPopover
import com.velvet.tv.ui.components.VelvetIcons
import com.velvet.tv.ui.components.VelvetMediaCard
import com.velvet.tv.ui.components.VelvetPrimaryPill
import com.velvet.tv.ui.components.VelvetSecondaryPill
import com.velvet.tv.ui.components.VelvetSkeletonHero
import com.velvet.tv.ui.components.VelvetSkeletonRow
import com.velvet.tv.ui.components.tvLongPressClickable
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import java.util.Locale

private enum class DetailTab(val label: String) {
    Episodes("Episodes"),
    MoreLikeThis("More Like This"),
}

@OptIn(UnstableApi::class)
@kotlin.OptIn(ExperimentalTvMaterial3Api::class)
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
    val context = LocalContext.current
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

    // Hero trailer autoplay state
    var trailerUrl by remember { mutableStateOf<String?>(null) }
    var trailerReady by remember { mutableStateOf(false) }
    var trailerMuted by remember { mutableStateOf(true) }
    var trailerFailed by remember { mutableStateOf(false) }

    val primaryCtaFocus = remember { FocusRequester() }

    LaunchedEffect(mediaType, mediaId) {
        statusMessage = null
        trailerUrl = null
        trailerReady = false
        trailerFailed = false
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

    // Resolve direct playable trailer URL after a short idle beat so backdrop renders immediately
    LaunchedEffect(detail?.id) {
        val current = detail ?: return@LaunchedEffect
        delay(650L)
        val resolved = runCatching { bridge.resolveTrailerUrl(current) }.getOrNull()
        if (!resolved.isNullOrBlank()) {
            trailerUrl = resolved
        }
    }

    val trailerPlayer = remember(trailerUrl) {
        val url = trailerUrl ?: return@remember null
        val dsFactory = DefaultHttpDataSource.Factory()
            .setAllowCrossProtocolRedirects(true)
            .setConnectTimeoutMs(10_000)
            .setReadTimeoutMs(15_000)
            .setUserAgent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Chrome/131.0 Safari/537.36")
        ExoPlayer.Builder(context)
            .setMediaSourceFactory(DefaultMediaSourceFactory(dsFactory))
            .build()
            .apply {
                volume = 0f
                repeatMode = Player.REPEAT_MODE_ONE
                playWhenReady = true
                val itemBuilder = Media3Item.Builder().setUri(Uri.parse(url))
                if (url.contains(".m3u8", ignoreCase = true)) {
                    itemBuilder.setMimeType(MimeTypes.APPLICATION_M3U8)
                }
                setMediaItem(itemBuilder.build())
                prepare()
            }
    }

    DisposableEffect(trailerPlayer) {
        val player = trailerPlayer ?: return@DisposableEffect onDispose {}
        val listener = object : Player.Listener {
            override fun onRenderedFirstFrame() {
                trailerReady = true
            }

            override fun onPlayerError(error: PlaybackException) {
                trailerFailed = true
                trailerReady = false
            }
        }
        player.addListener(listener)
        onDispose {
            player.removeListener(listener)
            player.release()
        }
    }

    LaunchedEffect(trailerPlayer, trailerMuted) {
        trailerPlayer?.volume = if (trailerMuted) 0f else 1f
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
        trailerPlayer?.pause()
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
            Column(
                modifier = Modifier
                    .fillMaxSize()
                    .padding(horizontal = 24.dp, vertical = 20.dp),
                verticalArrangement = Arrangement.spacedBy(24.dp),
            ) {
                VelvetSkeletonHero(modifier = Modifier.fillMaxWidth())
                VelvetSkeletonRow(
                    cardWidth = 236.dp,
                    cardHeight = 133.dp,
                    count = 4,
                )
            }
            return@Box
        }

        val bestStream = remember(streams) { bridge.pickBest4kHdrStream(streams) }
        val isTv = current.mediaType == "tv"
        val videoAlpha by animateFloatAsState(
            targetValue = if (trailerReady && !trailerFailed && trailerPlayer != null) 1f else 0f,
            animationSpec = tween(520, easing = VelvetEaseOut),
            label = "trailerCrossfade",
        )

        // Full-bleed backdrop + optional muted autoplay trailer crossfade
        Box(
            modifier = Modifier
                .fillMaxWidth()
                .height(470.dp),
        ) {
            AsyncImage(
                model = current.backdropUrl ?: current.posterUrl,
                contentDescription = current.title,
                contentScale = ContentScale.Crop,
                modifier = Modifier.fillMaxSize(),
            )
            if (trailerPlayer != null && !trailerFailed) {
                AndroidView(
                    factory = { ctx ->
                        PlayerView(ctx).apply {
                            useController = false
                            resizeMode = AspectRatioFrameLayout.RESIZE_MODE_ZOOM
                            layoutParams = FrameLayout.LayoutParams(
                                ViewGroup.LayoutParams.MATCH_PARENT,
                                ViewGroup.LayoutParams.MATCH_PARENT,
                            )
                            player = trailerPlayer
                        }
                    },
                    update = { view ->
                        if (view.player !== trailerPlayer) {
                            view.player = trailerPlayer
                        }
                    },
                    modifier = Modifier
                        .fillMaxSize()
                        .graphicsLayer { alpha = videoAlpha },
                )
            }
        }

        // Cinema vignette fades to pure OLED #000000
        Box(
            modifier = Modifier
                .fillMaxSize()
                .background(
                    Brush.horizontalGradient(
                        colorStops = arrayOf(
                            0.0f to VelvetPureBlack.copy(alpha = 0.94f),
                            0.38f to VelvetPureBlack.copy(alpha = 0.72f),
                            0.72f to Color.Transparent,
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
                            0.0f to VelvetPureBlack.copy(alpha = 0.24f),
                            0.46f to VelvetPureBlack.copy(alpha = 0.68f),
                            0.67f to VelvetPureBlack,
                            1.0f to VelvetPureBlack,
                        )
                    )
                ),
        )

        TvLazyColumn(
            modifier = Modifier.fillMaxSize(),
            contentPadding = PaddingValues(start = 24.dp, end = 40.dp, top = 36.dp, bottom = 36.dp),
            verticalArrangement = Arrangement.spacedBy(20.dp),
        ) {
            // Bounded hero metadata block (never fills whole width)
            item(key = "hero") {
                Column(
                    modifier = Modifier.fillMaxWidth(0.52f),
                    verticalArrangement = Arrangement.spacedBy(9.dp),
                ) {
                    Text(
                        text = if (isTv) "SERIES" else "FILM",
                        color = VelvetMuted,
                        fontSize = 11.sp,
                        fontWeight = FontWeight.SemiBold,
                        letterSpacing = 2.6.sp,
                    )

                    Text(
                        text = current.title,
                        color = VelvetFg,
                        fontSize = 38.sp,
                        lineHeight = 42.sp,
                        fontWeight = FontWeight.ExtraBold,
                        maxLines = 2,
                        overflow = TextOverflow.Ellipsis,
                    )

                    // Rich metadata row: IMDb gold rating, Match %, Year, Runtime / Seasons, subtle format tags
                    Row(
                        horizontalArrangement = Arrangement.spacedBy(10.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        val imdbLabel = when {
                            !current.imdbRating.isNullOrBlank() -> {
                                val votes = current.imdbVotes?.takeIf { it.isNotBlank() }?.let { " · $it" }.orEmpty()
                                "IMDb ${current.imdbRating}$votes"
                            }
                            current.rating > 0.0 -> String.format(Locale.US, "IMDb %.1f", current.rating)
                            else -> null
                        }
                        if (imdbLabel != null) {
                            Text(
                                text = imdbLabel,
                                color = VelvetStar,
                                fontSize = 12.sp,
                                fontWeight = FontWeight.SemiBold,
                            )
                        }

                        val metaParts = buildList {
                            current.matchPercent?.takeIf { it > 0 }?.let { add("$it% Match") }
                            current.year?.let { add(it) }
                            val rt = current.runtimeMins ?: current.runtime
                            rt?.takeIf { it > 0 }?.let { add("${it}m") }
                            if (isTv && current.seasons.isNotEmpty()) {
                                add("${current.seasons.size} ${if (current.seasons.size == 1) "Season" else "Seasons"}")
                            }
                            bestStream?.quality?.let { add(it) }
                            bestStream?.hdr?.let { add(it) }
                            bestStream?.audio?.let { add(it) }
                        }
                        if (metaParts.isNotEmpty()) {
                            Text(
                                text = metaParts.joinToString("  ·  "),
                                color = VelvetMuted,
                                fontSize = 12.sp,
                                fontWeight = FontWeight.Medium,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                    }

                    if (!current.tagline.isNullOrBlank()) {
                        Text(
                            text = current.tagline.orEmpty(),
                            color = VelvetMuted.copy(alpha = 0.85f),
                            fontSize = 13.sp,
                            fontStyle = FontStyle.Italic,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }

                    Text(
                        text = current.overview,
                        color = VelvetFg.copy(alpha = 0.90f),
                        fontSize = 13.5.sp,
                        lineHeight = 19.sp,
                        maxLines = 3,
                        overflow = TextOverflow.Ellipsis,
                    )

                    val genresAndCast = buildList {
                        if (current.genres.isNotEmpty()) {
                            add(current.genres.take(3).joinToString(", "))
                        }
                        if (current.cast.isNotEmpty()) {
                            add(current.cast.take(3).joinToString(", ") { it.name })
                        }
                    }
                    if (genresAndCast.isNotEmpty()) {
                        Text(
                            text = genresAndCast.joinToString("  ·  "),
                            color = VelvetFaint,
                            fontSize = 12.sp,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }

                    Spacer(Modifier.height(6.dp))

                    // Action row
                    Row(
                        horizontalArrangement = Arrangement.spacedBy(10.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        val playLabel = when {
                            startingStream -> "Starting…"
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
                                label = "My List",
                                icon = if (inMyList) VelvetIcons.Check else VelvetIcons.MyList,
                                active = inMyList,
                                onClick = { onToggleMyList(detailAsMediaItem(current)) },
                            )
                        }

                        if (onOpenSources != null) {
                            VelvetSecondaryPill(
                                label = if (loadingStreams) "Sources…" else "Sources (${streams.size})",
                                icon = VelvetIcons.Sources,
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

                        if (trailerReady && !trailerFailed && trailerPlayer != null) {
                            VelvetSecondaryPill(
                                label = if (trailerMuted) "Muted" else "Sound On",
                                active = !trailerMuted,
                                onClick = { trailerMuted = !trailerMuted },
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

            // Tabs + INLINE Season dropdown directly beside Episodes / More Like This
            item(key = "tabs_bar") {
                Row(
                    horizontalArrangement = Arrangement.spacedBy(24.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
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

                    if (isTv && current.seasons.isNotEmpty()) {
                        Spacer(Modifier.width(4.dp))
                        Box {
                            VelvetSecondaryPill(
                                label = "Season $selectedSeason",
                                icon = VelvetIcons.ChevronDown,
                                onClick = { showSeasonMenu = !showSeasonMenu },
                            )
                            if (showSeasonMenu) {
                                VelvetFrostedPopover(
                                    modifier = Modifier
                                        .align(Alignment.TopStart)
                                        .padding(top = 46.dp)
                                        .width(168.dp),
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
                                                            sFocused -> VelvetFocusPillFill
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
                                                        colorFilter = ColorFilter.tint(VelvetFg),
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

            // Horizontal 16:9 Episodes strip OR More Like This row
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
        }
    }
}

@kotlin.OptIn(ExperimentalTvMaterial3Api::class)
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
            fontWeight = if (selected || focused) FontWeight.SemiBold else FontWeight.Medium,
        )
        Spacer(Modifier.height(6.dp))
        Box(
            modifier = Modifier
                .width(if (selected) 44.dp else 0.dp)
                .height(2.dp)
                .clip(RoundedCornerShape(999.dp))
                .background(if (selected) VelvetFg else Color.Transparent),
        )
    }
}

@kotlin.OptIn(ExperimentalTvMaterial3Api::class)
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
    val scale by animateFloatAsState(
        targetValue = if (focused) 1.04f else 1f,
        animationSpec = tween(VelvetFocusDurationMs, easing = VelvetEaseOut),
        label = "epCardScale",
    )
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
                .graphicsLayer {
                    scaleX = scale
                    scaleY = scale
                }
                .clip(shape)
                .background(VelvetElevated)
                .then(
                    when {
                        focused -> Modifier.border(1.5.dp, VelvetFg, shape)
                        isSelected -> Modifier.border(1.dp, VelvetFocusRing.copy(alpha = 0.4f), shape)
                        else -> Modifier
                    }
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
