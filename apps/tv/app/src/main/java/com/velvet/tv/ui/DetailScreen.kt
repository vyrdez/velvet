package com.velvet.tv.ui

import android.net.Uri
import android.util.Log
import android.view.TextureView
import android.view.ViewGroup
import android.widget.FrameLayout
import androidx.activity.compose.BackHandler
import androidx.annotation.OptIn
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsFocusedAsState
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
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
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.compose.ui.zIndex
import androidx.media3.common.MediaItem as Media3Item
import androidx.media3.common.MimeTypes
import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import androidx.media3.common.VideoSize
import androidx.media3.common.util.UnstableApi
import androidx.media3.datasource.DefaultHttpDataSource
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.exoplayer.hls.HlsMediaSource
import androidx.media3.exoplayer.source.DefaultMediaSourceFactory
import androidx.media3.ui.AspectRatioFrameLayout
import androidx.tv.foundation.PivotOffsets
import androidx.tv.foundation.lazy.list.TvLazyColumn
import androidx.tv.foundation.lazy.list.TvLazyRow
import androidx.tv.foundation.lazy.list.items
import androidx.tv.foundation.lazy.list.rememberTvLazyListState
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
import com.velvet.tv.model.TvMediaTrailer
import com.velvet.tv.model.TvSettings
import com.velvet.tv.model.UserReaction
import com.velvet.tv.theme.ButtonRadius
import com.velvet.tv.theme.CardRadius
import com.velvet.tv.theme.FocusCornerRadius
import com.velvet.tv.theme.TvSafeMarginX
import com.velvet.tv.theme.TvSafeMarginY
import com.velvet.tv.theme.VelvetActivePillFill
import com.velvet.tv.theme.VelvetEaseOut
import com.velvet.tv.theme.VelvetElevated
import com.velvet.tv.theme.VelvetFaint
import com.velvet.tv.theme.VelvetFg
import com.velvet.tv.theme.VelvetFocusBorderWidth
import com.velvet.tv.theme.VelvetFocusDurationMs
import com.velvet.tv.theme.VelvetFocusFill
import com.velvet.tv.theme.VelvetFocusHalo
import com.velvet.tv.theme.VelvetFocusRing
import com.velvet.tv.theme.VelvetFocusRingSoft
import com.velvet.tv.theme.VelvetFocusScale
import com.velvet.tv.theme.VelvetLive
import com.velvet.tv.theme.VelvetMuted
import com.velvet.tv.theme.VelvetPureBlack
import com.velvet.tv.theme.VelvetRed
import com.velvet.tv.theme.VelvetSecondaryFill
import com.velvet.tv.theme.VelvetSecondaryText
import com.velvet.tv.theme.VelvetStar
import com.velvet.tv.ui.components.LocalVelvetLogoLoader
import com.velvet.tv.ui.components.VelvetIcons
import com.velvet.tv.ui.components.VelvetMediaCard
import com.velvet.tv.ui.components.VelvetPickerOption
import com.velvet.tv.ui.components.VelvetPrimaryPill
import com.velvet.tv.ui.components.VelvetSecondaryPill
import com.velvet.tv.ui.components.VelvetSkeletonHero
import com.velvet.tv.ui.components.VelvetSkeletonRow
import com.velvet.tv.ui.components.VelvetTvPickerModal
import com.velvet.tv.ui.components.truncateAtWordBoundary
import com.velvet.tv.ui.components.tvLongPressClickable
import com.velvet.tv.ui.components.velvetBlockFocusWhen
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import java.util.Locale

private const val TAG_PLAYER = "VelvetPlayer"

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
    onPlayStream: (title: String, source: StreamSource, activeInfo: ActiveStreamInfo, allSources: List<StreamSource>) -> Unit,
    inMyList: Boolean = false,
    resumeSeason: Int? = null,
    resumeEpisode: Int? = null,
    resumeProgressFraction: Float = 0f,
    onToggleMyList: ((MediaItem) -> Unit)? = null,
    onOpenSources: ((title: String, sources: List<StreamSource>, season: Int?, episode: Int?) -> Unit)? = null,
    onOpenDetail: ((MediaItem) -> Unit)? = null,
    onContextMenu: ((ContextMenuTarget) -> Unit)? = null,
    settings: TvSettings = TvSettings(),
    userReaction: UserReaction = UserReaction.NONE,
    onSetReaction: ((UserReaction) -> Unit)? = null,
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
    var showSeasonPicker by remember { mutableStateOf(false) }
    var localReaction by remember(mediaType, mediaId, userReaction) { mutableStateOf(userReaction) }

    // Hero autoplay trailer state
    var resolvedTrailer by remember { mutableStateOf<TvMediaTrailer?>(null) }
    var trailerHasFirstFrame by remember { mutableStateOf(false) }
    var trailerAspectRatio by remember { mutableStateOf(16f / 9f) }
    var trailerMuted by remember { mutableStateOf(true) }
    var trailerPaused by remember { mutableStateOf(false) }
    var trailerStoppedByUser by remember { mutableStateOf(false) }
    var trailerFailed by remember { mutableStateOf(false) }
    var logoLoadFailed by remember(mediaType, mediaId) { mutableStateOf(false) }
    var fetchedLogoUrl by remember(mediaType, mediaId) { mutableStateOf<String?>(null) }
    var hadTrailerActive by remember(mediaType, mediaId) { mutableStateOf(false) }
    val logoLoader = LocalVelvetLogoLoader.current

    val primaryCtaFocus = remember { FocusRequester() }
    val trailerStopFocus = remember { FocusRequester() }
    val seasonTriggerFocus = remember { FocusRequester() }
    val listState = rememberTvLazyListState()

    LaunchedEffect(mediaType, mediaId) {
        statusMessage = null
        resolvedTrailer = null
        trailerHasFirstFrame = false
        trailerFailed = false
        trailerStoppedByUser = false
        trailerPaused = false
        trailerMuted = true
        logoLoadFailed = false
        fetchedLogoUrl = null
        hadTrailerActive = false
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

    LaunchedEffect(detail?.id, detail?.mediaType, detail?.logoUrl, logoLoader) {
        val current = detail ?: return@LaunchedEffect
        if (!current.logoUrl.isNullOrBlank()) {
            fetchedLogoUrl = current.logoUrl
            return@LaunchedEffect
        }
        val url = runCatching {
            logoLoader?.invoke(current.mediaType, current.id)
                ?: bridge.getMediaLogoUrl(current.mediaType, current.id)
        }.getOrNull()
        if (!url.isNullOrBlank()) {
            fetchedLogoUrl = url
        }
    }

    // Resolve playable HLS/MP4 trailer with matching User-Agent after a short dwell
    LaunchedEffect(detail?.id, settings.detailTrailerAutoplay, settings.hoverPreviewDwellMs) {
        val current = detail ?: return@LaunchedEffect
        if (!settings.detailTrailerAutoplay) {
            resolvedTrailer = null
            return@LaunchedEffect
        }
        val dwellMs = settings.hoverPreviewDwellMs.takeIf { it > 0 }?.toLong() ?: 700L
        delay(dwellMs)
        val trailer = runCatching { bridge.resolveTrailer(current) }.getOrNull()
        if (trailer != null && trailer.url.isNotBlank()) {
            Log.i(TAG_PLAYER, "Detail trailer resolved title=${current.title} hls=${isHlsUrl(trailer.url)}")
            resolvedTrailer = trailer
        } else {
            Log.w(TAG_PLAYER, "Detail trailer unavailable title=${current.title} key=${current.trailerKey}")
        }
    }

    val trailerPlayer = remember(resolvedTrailer) {
        val trailer = resolvedTrailer ?: return@remember null
        val userAgent = trailer.userAgent?.takeIf { it.isNotBlank() } ?: VelvetCoreBridge.TRAILER_USER_AGENT
        val dsFactory = DefaultHttpDataSource.Factory()
            .setAllowCrossProtocolRedirects(true)
            .setConnectTimeoutMs(12_000)
            .setReadTimeoutMs(20_000)
            .setUserAgent(userAgent)

        val isHls = isHlsUrl(trailer.url)
        val mediaItem = Media3Item.Builder()
            .setUri(Uri.parse(trailer.url))
            .apply {
                if (isHls) setMimeType(MimeTypes.APPLICATION_M3U8)
            }
            .build()

        ExoPlayer.Builder(context)
            .setMediaSourceFactory(DefaultMediaSourceFactory(dsFactory))
            .build()
            .apply {
                volume = 0f
                repeatMode = Player.REPEAT_MODE_ONE
                playWhenReady = true
                if (isHls) {
                    setMediaSource(HlsMediaSource.Factory(dsFactory).createMediaSource(mediaItem))
                } else {
                    setMediaItem(mediaItem)
                }
                prepare()
            }
    }

    DisposableEffect(trailerPlayer) {
        val player = trailerPlayer ?: return@DisposableEffect onDispose {}
        val listener = object : Player.Listener {
            override fun onRenderedFirstFrame() {
                Log.i(TAG_PLAYER, "Detail trailer first frame rendered")
                trailerHasFirstFrame = true
            }

            override fun onVideoSizeChanged(videoSize: VideoSize) {
                if (videoSize.width > 0 && videoSize.height > 0) {
                    trailerAspectRatio =
                        (videoSize.width * videoSize.pixelWidthHeightRatio) / videoSize.height.toFloat()
                }
            }

            override fun onPlayerError(error: PlaybackException) {
                Log.w(TAG_PLAYER, "Detail trailer playback error: ${error.errorCodeName} ${error.message}")
                trailerFailed = true
                trailerHasFirstFrame = false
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

    LaunchedEffect(trailerPlayer, trailerPaused, trailerStoppedByUser) {
        val player = trailerPlayer ?: return@LaunchedEffect
        if (trailerStoppedByUser || trailerPaused) {
            player.pause()
        } else {
            player.play()
        }
    }

    val trailerActive = trailerHasFirstFrame && !trailerFailed && !trailerStoppedByUser && trailerPlayer != null

    fun stopTrailer() {
        trailerStoppedByUser = true
        trailerPaused = false
        trailerPlayer?.pause()
    }

    BackHandler(enabled = trailerActive && !showSeasonPicker) {
        stopTrailer()
    }

    // Keep focus deterministic across trailer <-> hero transitions so focus is never lost
    LaunchedEffect(trailerActive) {
        if (trailerActive) {
            hadTrailerActive = true
            withFrameNanos { }
            runCatching { trailerStopFocus.requestFocus() }
        } else if (hadTrailerActive) {
            hadTrailerActive = false
            withFrameNanos { }
            runCatching { primaryCtaFocus.requestFocus() }
        }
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
            withFrameNanos { }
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
            statusMessage = null
            runCatching { bridge.startStream(source) }
                .onSuccess { active ->
                    startingStream = false
                    onPlayStream(displayTitle, source, active, streams)
                }
                .onFailure { err ->
                    startingStream = false
                    statusMessage = "Stream start failed: ${err.message}"
                }
        }
    }

    fun toggleReaction(target: UserReaction) {
        val next = if (localReaction == target) UserReaction.NONE else target
        localReaction = next
        onSetReaction?.invoke(next)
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
                    .padding(horizontal = TvSafeMarginX, vertical = TvSafeMarginY),
                verticalArrangement = Arrangement.spacedBy(20.dp),
            ) {
                VelvetSkeletonHero(modifier = Modifier.fillMaxWidth())
                VelvetSkeletonRow(
                    cardWidth = 224.dp,
                    cardHeight = 126.dp,
                    count = 4,
                )
            }
            return@Box
        }

        val bestStream = remember(streams) { bridge.pickBest4kHdrStream(streams) }
        val isTv = current.mediaType == "tv"
        val videoAlpha by animateFloatAsState(
            targetValue = if (trailerActive) 1f else 0f,
            animationSpec = tween(420, easing = VelvetEaseOut),
            label = "trailerCrossfade",
        )
        val heroChromeAlpha by animateFloatAsState(
            targetValue = if (trailerActive) 0f else 1f,
            animationSpec = tween(320, easing = VelvetEaseOut),
            label = "heroChromeAlpha",
        )
        val trailerControlsAlpha by animateFloatAsState(
            targetValue = if (trailerActive) 1f else 0f,
            animationSpec = tween(320, easing = VelvetEaseOut),
            label = "trailerControlsAlpha",
        )
        val clampUpKey = Modifier.onPreviewKeyEvent { event ->
            event.type == KeyEventType.KeyDown && event.key == Key.DirectionUp
        }

        TvLazyColumn(
            state = listState,
            pivotOffsets = PivotOffsets(parentFraction = 0.42f, childFraction = 0f),
            modifier = Modifier
                .fillMaxSize()
                .velvetBlockFocusWhen(showSeasonPicker),
            contentPadding = PaddingValues(bottom = 48.dp),
            verticalArrangement = Arrangement.spacedBy(16.dp),
        ) {
            // Uncluttered Netflix-style 16:9 hero stage blended smoothly to #000000 at the bottom
            item(key = "hero") {
                Box(
                    modifier = Modifier
                        .fillMaxWidth()
                        .height(432.dp)
                        .clipToBounds()
                        .background(VelvetPureBlack)
                        .zIndex(0f),
                ) {
                    AsyncImage(
                        model = current.backdropUrl ?: current.posterUrl,
                        contentDescription = current.title,
                        contentScale = ContentScale.Crop,
                        modifier = Modifier.fillMaxSize(),
                    )
                    if (trailerPlayer != null && !trailerFailed && !trailerStoppedByUser) {
                        AndroidView(
                            factory = { ctx ->
                                val frame = AspectRatioFrameLayout(ctx).apply {
                                    resizeMode = AspectRatioFrameLayout.RESIZE_MODE_ZOOM
                                    clipChildren = true
                                    clipToPadding = true
                                    isFocusable = false
                                    isFocusableInTouchMode = false
                                    isClickable = false
                                    setAspectRatio(trailerAspectRatio)
                                    layoutParams = FrameLayout.LayoutParams(
                                        ViewGroup.LayoutParams.MATCH_PARENT,
                                        ViewGroup.LayoutParams.MATCH_PARENT,
                                    )
                                }
                                val textureView = TextureView(ctx).apply {
                                    isFocusable = false
                                    isFocusableInTouchMode = false
                                    isClickable = false
                                    layoutParams = FrameLayout.LayoutParams(
                                        ViewGroup.LayoutParams.MATCH_PARENT,
                                        ViewGroup.LayoutParams.MATCH_PARENT,
                                    )
                                }
                                frame.addView(textureView)
                                frame.tag = textureView
                                trailerPlayer.setVideoTextureView(textureView)
                                frame
                            },
                            update = { frame ->
                                frame.setAspectRatio(trailerAspectRatio)
                                val tv = frame.tag as? TextureView
                                if (tv != null) {
                                    trailerPlayer.setVideoTextureView(tv)
                                }
                            },
                            onRelease = { frame ->
                                val tv = frame.tag as? TextureView
                                if (tv != null) {
                                    trailerPlayer.clearVideoTextureView(tv)
                                }
                            },
                            modifier = Modifier
                                .fillMaxSize()
                                .clipToBounds()
                                .graphicsLayer { alpha = videoAlpha },
                        )
                    }

                    // Feathered cinema gradients fading smoothly to pure OLED #000000
                    Box(
                        modifier = Modifier
                            .fillMaxSize()
                            .background(
                                Brush.horizontalGradient(
                                    colorStops = arrayOf(
                                        0.0f to VelvetPureBlack.copy(alpha = 0.86f),
                                        0.38f to VelvetPureBlack.copy(alpha = 0.48f),
                                        0.72f to Color.Transparent,
                                    ),
                                ),
                            ),
                    )
                    Box(
                        modifier = Modifier
                            .fillMaxSize()
                            .background(
                                Brush.verticalGradient(
                                    colorStops = arrayOf(
                                        0.0f to VelvetPureBlack.copy(alpha = 0.16f),
                                        0.55f to VelvetPureBlack.copy(alpha = 0.24f),
                                        0.82f to VelvetPureBlack.copy(alpha = 0.78f),
                                        1.0f to VelvetPureBlack,
                                    ),
                                ),
                            ),
                    )

                    // Hero lower-left: ONLY title/logo + primary action buttons (fades out cleanly in trailer mode)
                    Column(
                        modifier = Modifier
                            .align(Alignment.BottomStart)
                            .fillMaxWidth()
                            .padding(horizontal = TvSafeMarginX, vertical = 20.dp)
                            .graphicsLayer { alpha = heroChromeAlpha }
                            .velvetBlockFocusWhen(trailerActive),
                        verticalArrangement = Arrangement.spacedBy(14.dp),
                    ) {
                        val logoUrl = (current.logoUrl ?: fetchedLogoUrl)?.takeIf { it.isNotBlank() }
                        if (logoUrl != null && !logoLoadFailed) {
                            AsyncImage(
                                model = logoUrl,
                                contentDescription = current.title,
                                contentScale = ContentScale.Fit,
                                alignment = Alignment.BottomStart,
                                onError = { logoLoadFailed = true },
                                modifier = Modifier
                                    .widthIn(max = 360.dp)
                                    .heightIn(max = 96.dp),
                            )
                        } else {
                            Text(
                                text = current.title,
                                color = VelvetFg,
                                fontSize = 36.sp,
                                lineHeight = 40.sp,
                                fontWeight = FontWeight.ExtraBold,
                                maxLines = 2,
                                overflow = TextOverflow.Ellipsis,
                                modifier = Modifier.fillMaxWidth(0.56f),
                            )
                        }

                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .then(clampUpKey)
                                .onFocusChanged { focusState ->
                                    if (focusState.hasFocus) {
                                        scope.launch { listState.animateScrollToItem(0) }
                                    }
                                },
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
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
                                onClick = {
                                    val target = bestStream
                                    if (settings.playBehavior == "ask_source" && onOpenSources != null) {
                                        trailerPlayer?.pause()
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
                                    } else {
                                        target?.let { launchBestOrSource(it) }
                                    }
                                },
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

                            ReactionIconButton(
                                icon = VelvetIcons.Heart,
                                contentDescription = "Love",
                                active = localReaction == UserReaction.LOVE,
                                onClick = { toggleReaction(UserReaction.LOVE) },
                            )
                            ReactionIconButton(
                                icon = VelvetIcons.ThumbUp,
                                contentDescription = "Like",
                                active = localReaction == UserReaction.LIKE,
                                onClick = { toggleReaction(UserReaction.LIKE) },
                            )
                            ReactionIconButton(
                                icon = VelvetIcons.ThumbDown,
                                contentDescription = "Dislike",
                                active = localReaction == UserReaction.DISLIKE,
                                onClick = { toggleReaction(UserReaction.DISLIKE) },
                            )

                            if (onOpenSources != null && settings.showSourcesInDetail) {
                                VelvetSecondaryPill(
                                    label = "Sources",
                                    icon = VelvetIcons.Sources,
                                    onClick = {
                                        trailerPlayer?.pause()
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
                    }

                    // Minimal trailer mode controls (lower-left Stop/Pause, lower-right Mute/Unmute)
                    Row(
                        modifier = Modifier
                            .align(Alignment.BottomStart)
                            .fillMaxWidth()
                            .padding(horizontal = TvSafeMarginX, vertical = 20.dp)
                            .graphicsLayer { alpha = trailerControlsAlpha }
                            .velvetBlockFocusWhen(!trailerActive)
                            .then(clampUpKey)
                            .onFocusChanged { focusState ->
                                if (focusState.hasFocus) {
                                    scope.launch { listState.animateScrollToItem(0) }
                                }
                            },
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Row(
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            VelvetSecondaryPill(
                                label = "Stop Trailer",
                                icon = VelvetIcons.Close,
                                onClick = { stopTrailer() },
                                modifier = Modifier.focusRequester(trailerStopFocus),
                            )
                            VelvetSecondaryPill(
                                label = if (trailerPaused) "Resume Trailer" else "Pause",
                                icon = if (trailerPaused) VelvetIcons.Play else VelvetIcons.Pause,
                                onClick = { trailerPaused = !trailerPaused },
                            )
                        }

                        VelvetSecondaryPill(
                            label = if (trailerMuted) "Muted" else "Sound",
                            icon = if (trailerMuted) VelvetIcons.VolumeMute else VelvetIcons.Volume,
                            active = !trailerMuted,
                            onClick = { trailerMuted = !trailerMuted },
                        )
                    }
                }
            }

            // Metadata row, tagline, synopsis, genres & cast cleanly BELOW the hero
            item(key = "details_meta") {
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .zIndex(1f)
                        .background(VelvetPureBlack)
                        .padding(horizontal = TvSafeMarginX),
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Row(
                        horizontalArrangement = Arrangement.spacedBy(10.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        val imdbLabel = when {
                            settings.showImdbBadge && !current.imdbRating.isNullOrBlank() -> {
                                "IMDb ${current.imdbRating}"
                            }
                            settings.showTmdbBadge && current.rating > 0.0 -> {
                                String.format(Locale.US, "IMDb %.1f", current.rating)
                            }
                            else -> null
                        }
                        if (imdbLabel != null) {
                            Box(
                                modifier = Modifier
                                    .clip(RoundedCornerShape(5.dp))
                                    .background(VelvetStar.copy(alpha = 0.16f))
                                    .padding(horizontal = 6.dp, vertical = 2.dp),
                            ) {
                                Text(
                                    text = imdbLabel,
                                    color = VelvetStar,
                                    fontSize = 11.5.sp,
                                    fontWeight = FontWeight.Bold,
                                )
                            }
                        }

                        val matchPct = current.matchPercent?.takeIf { it > 0 }
                            ?: if (current.rating > 0.0) (current.rating * 10.0).toInt().coerceIn(60, 99) else null
                        if (matchPct != null) {
                            Text(
                                text = "$matchPct% Match",
                                color = VelvetLive,
                                fontSize = 12.sp,
                                fontWeight = FontWeight.SemiBold,
                            )
                        }

                        val metaParts = buildList {
                            current.year?.takeIf { it.isNotBlank() }?.let { add(it) }
                            val rt = current.runtimeMins ?: current.runtime
                            rt?.takeIf { it > 0 }?.let { add(formatRuntime(it)) }
                            if (isTv && current.seasons.isNotEmpty()) {
                                add("${current.seasons.size} ${if (current.seasons.size == 1) "Season" else "Seasons"}")
                            }
                            bestStream?.quality?.let { add(it) }
                            bestStream?.hdr?.let { add(it) }
                        }
                        if (metaParts.isNotEmpty()) {
                            Text(
                                text = metaParts.joinToString("  ·  "),
                                color = VelvetSecondaryText,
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
                            color = VelvetSecondaryText.copy(alpha = 0.86f),
                            fontSize = 12.5.sp,
                            fontStyle = FontStyle.Italic,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                            modifier = Modifier.fillMaxWidth(0.76f),
                        )
                    }

                    val boundedOverview = remember(current.overview) {
                        truncateAtWordBoundary(current.overview, 260)
                    }
                    if (boundedOverview.isNotBlank()) {
                        Text(
                            text = boundedOverview,
                            color = VelvetSecondaryText,
                            fontSize = 13.5.sp,
                            lineHeight = 19.sp,
                            maxLines = 3,
                            overflow = TextOverflow.Ellipsis,
                            modifier = Modifier.fillMaxWidth(0.72f),
                        )
                    }

                    if (current.genres.isNotEmpty() || current.cast.isNotEmpty()) {
                        Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
                            if (current.genres.isNotEmpty()) {
                                Text(
                                    text = current.genres.take(5).joinToString(" · "),
                                    color = VelvetMuted,
                                    fontSize = 11.5.sp,
                                    fontWeight = FontWeight.Medium,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                )
                            }
                            if (current.cast.isNotEmpty()) {
                                Text(
                                    text = "Starring: ${current.cast.take(5).joinToString(", ") { it.name }}",
                                    color = VelvetSecondaryText.copy(alpha = 0.80f),
                                    fontSize = 11.5.sp,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                )
                            }
                        }
                    }

                    if (!statusMessage.isNullOrBlank()) {
                        Text(
                            text = statusMessage.orEmpty(),
                            color = VelvetMuted,
                            fontSize = 11.5.sp,
                        )
                    }
                }
            }

            // Tabs + INLINE Season picker trigger directly beside Episodes / More Like This
            item(key = "tabs_bar") {
                Row(
                    modifier = Modifier.padding(horizontal = TvSafeMarginX),
                    horizontalArrangement = Arrangement.spacedBy(20.dp),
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
                        VelvetSecondaryPill(
                            label = "Season $selectedSeason",
                            icon = VelvetIcons.ChevronDown,
                            onClick = { showSeasonPicker = true },
                            modifier = Modifier.focusRequester(seasonTriggerFocus),
                        )
                    }
                }
            }

            // Horizontal 16:9 Episodes strip OR More Like This row
            item(key = "tab_content") {
                if (activeTab == DetailTab.Episodes && isTv) {
                    TvLazyRow(
                        contentPadding = PaddingValues(horizontal = TvSafeMarginX),
                        horizontalArrangement = Arrangement.spacedBy(14.dp),
                    ) {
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
                                            ),
                                        )
                                    }
                                } else {
                                    null
                                },
                            )
                        }
                    }
                } else {
                    MoreLikeThisRow(
                        recommendations = current.recommendations,
                        onOpenDetail = onOpenDetail,
                        onContextMenu = onContextMenu,
                    )
                }
            }

            // Also surface More Like This row cleanly below Episodes for series
            if (isTv && activeTab == DetailTab.Episodes && current.recommendations.isNotEmpty()) {
                item(key = "more_like_this_below") {
                    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                        Spacer(Modifier.height(4.dp))
                        Text(
                            text = "More Like This",
                            color = VelvetFg,
                            fontSize = 15.sp,
                            fontWeight = FontWeight.SemiBold,
                            modifier = Modifier.padding(horizontal = TvSafeMarginX),
                        )
                        MoreLikeThisRow(
                            recommendations = current.recommendations,
                            onOpenDetail = onOpenDetail,
                            onContextMenu = onContextMenu,
                        )
                    }
                }
            }
        }

        // Translucent blurred-glass Season picker modal (replaces mouse dropdown!)
        val seasonOptions = remember(current.seasons) {
            current.seasons.map { s ->
                VelvetPickerOption(
                    value = s.seasonNumber,
                    label = "Season ${s.seasonNumber}",
                    subtitle = if (s.episodeCount > 0) "${s.episodeCount} episodes" else null,
                )
            }
        }
        VelvetTvPickerModal(
            visible = showSeasonPicker,
            title = "Select Season",
            subtitle = current.title,
            options = seasonOptions,
            selectedValue = selectedSeason,
            restoreFocusRequester = seasonTriggerFocus,
            onSelect = { seasonNum ->
                selectedSeason = seasonNum
                activeTab = DetailTab.Episodes
            },
            onDismiss = { showSeasonPicker = false },
        )
    }
}

@kotlin.OptIn(ExperimentalTvMaterial3Api::class)
@Composable
private fun MoreLikeThisRow(
    recommendations: List<MediaItem>,
    onOpenDetail: ((MediaItem) -> Unit)?,
    onContextMenu: ((ContextMenuTarget) -> Unit)?,
) {
    TvLazyRow(
        contentPadding = PaddingValues(horizontal = TvSafeMarginX),
        horizontalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        items(recommendations, key = { "${it.mediaType}-${it.id}" }) { rec ->
            val cardTitle = remember(rec.title) { truncateAtWordBoundary(rec.title, 34) }
            VelvetMediaCard(
                imageUrl = rec.backdropUrl ?: rec.posterUrl,
                title = rec.title,
                width = 216.dp,
                height = 122.dp,
                onClick = { onOpenDetail?.invoke(rec) },
                onLongClick = if (onContextMenu != null) {
                    { onContextMenu(ContextMenuTarget(item = rec)) }
                } else {
                    null
                },
                overlayContent = {
                    Column(
                        modifier = Modifier
                            .align(Alignment.BottomStart)
                            .fillMaxWidth()
                            .padding(horizontal = 10.dp, vertical = 8.dp),
                        verticalArrangement = Arrangement.spacedBy(1.dp),
                    ) {
                        Text(
                            text = cardTitle,
                            color = VelvetFg,
                            fontSize = 12.sp,
                            fontWeight = FontWeight.SemiBold,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                        rec.year?.takeIf { it.isNotBlank() }?.let { yr ->
                            Text(
                                text = yr,
                                color = VelvetSecondaryText.copy(alpha = 0.78f),
                                fontSize = 10.sp,
                                maxLines = 1,
                            )
                        }
                    }
                },
            )
        }
    }
}

@Composable
private fun ReactionIconButton(
    icon: ImageVector,
    contentDescription: String,
    active: Boolean,
    onClick: () -> Unit,
) {
    val interactionSource = remember { MutableInteractionSource() }
    val focused by interactionSource.collectIsFocusedAsState()
    val pressed by interactionSource.collectIsPressedAsState()
    val scale by animateFloatAsState(
        targetValue = when {
            pressed -> 0.97f
            focused -> VelvetFocusScale
            else -> 1f
        },
        animationSpec = tween(VelvetFocusDurationMs, easing = VelvetEaseOut),
        label = "reactionScale",
    )
    val bg by animateColorAsState(
        targetValue = when {
            focused -> VelvetFocusFill
            active -> VelvetActivePillFill
            else -> VelvetSecondaryFill
        },
        animationSpec = tween(VelvetFocusDurationMs, easing = VelvetEaseOut),
        label = "reactionBg",
    )
    val shape = RoundedCornerShape(ButtonRadius)

    Box(
        contentAlignment = Alignment.Center,
        modifier = Modifier
            .size(38.dp)
            .graphicsLayer {
                scaleX = scale
                scaleY = scale
            }
            .clip(shape)
            .background(bg)
            .then(
                when {
                    focused -> Modifier.border(VelvetFocusBorderWidth, VelvetFocusRing, shape)
                    active -> Modifier.border(1.25.dp, VelvetFocusRingSoft, shape)
                    else -> Modifier
                },
            )
            .clickable(interactionSource = interactionSource, indication = null, onClick = onClick),
    ) {
        Image(
            imageVector = icon,
            contentDescription = contentDescription,
            colorFilter = ColorFilter.tint(if (focused || active) VelvetFg else VelvetSecondaryText),
            modifier = Modifier.size(16.dp),
        )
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
    val shape = RoundedCornerShape(FocusCornerRadius)

    Column(
        modifier = Modifier
            .clip(shape)
            .background(if (focused) VelvetFocusFill else Color.Transparent)
            .then(
                if (focused) {
                    Modifier.border(VelvetFocusBorderWidth, VelvetFocusRing, shape)
                } else {
                    Modifier
                },
            )
            .clickable(interactionSource = interactionSource, indication = null, onClick = onClick)
            .padding(horizontal = 10.dp, vertical = 6.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Text(
            text = label,
            color = if (selected || focused) VelvetFg else VelvetSecondaryText.copy(alpha = 0.72f),
            fontSize = 14.5.sp,
            fontWeight = if (selected || focused) FontWeight.SemiBold else FontWeight.Medium,
        )
        Spacer(Modifier.height(4.dp))
        Box(
            modifier = Modifier
                .width(if (selected) 38.dp else 0.dp)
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
        targetValue = if (focused) VelvetFocusScale else 1f,
        animationSpec = tween(VelvetFocusDurationMs, easing = VelvetEaseOut),
        label = "epCardScale",
    )
    val shape = RoundedCornerShape(CardRadius)
    val boundedDescription = remember(episode.overview) {
        truncateAtWordBoundary(episode.overview, 74)
    }

    Column(
        modifier = Modifier
            .width(224.dp)
            .tvLongPressClickable(onClick = onClick, onLongClick = onLongClick)
            .clickable(interactionSource = interactionSource, indication = null, onClick = onClick),
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Box(
            modifier = Modifier
                .width(224.dp)
                .height(126.dp)
                .graphicsLayer {
                    scaleX = scale
                    scaleY = scale
                }
                .shadow(
                    elevation = if (focused) 12.dp else 0.dp,
                    shape = shape,
                    ambientColor = VelvetFocusHalo,
                    spotColor = VelvetFocusHalo,
                )
                .clip(shape)
                .background(VelvetElevated),
        ) {
            AsyncImage(
                model = episode.stillUrl ?: backdropFallback,
                contentDescription = episode.name,
                contentScale = ContentScale.Crop,
                modifier = Modifier.fillMaxSize(),
            )

            // Bottom gradient scrim for crisp E1 badge readability
            Box(
                modifier = Modifier
                    .align(Alignment.BottomStart)
                    .fillMaxWidth()
                    .height(44.dp)
                    .background(
                        Brush.verticalGradient(
                            colors = listOf(Color.Transparent, Color(0xCC000000)),
                        ),
                    ),
            )

            // Episode badge (E1) + runtime overlay
            Row(
                modifier = Modifier
                    .align(Alignment.BottomStart)
                    .fillMaxWidth()
                    .padding(horizontal = 8.dp, vertical = 6.dp),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Box(
                    modifier = Modifier
                        .clip(RoundedCornerShape(5.dp))
                        .background(Color(0xB8000000))
                        .padding(horizontal = 6.dp, vertical = 2.dp),
                ) {
                    Text(
                        text = "E${episode.episodeNumber}",
                        color = VelvetFg,
                        fontSize = 10.5.sp,
                        fontWeight = FontWeight.Bold,
                    )
                }
                episode.runtime?.takeIf { it > 0 }?.let { rt ->
                    Text(
                        text = "${rt}m",
                        color = VelvetSecondaryText,
                        fontSize = 10.5.sp,
                        fontWeight = FontWeight.Medium,
                    )
                }
            }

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

            // Crisp 9dp focus border drawn above image & scrim
            if (focused || isSelected) {
                Box(
                    modifier = Modifier
                        .fillMaxSize()
                        .border(
                            width = if (focused) VelvetFocusBorderWidth else 1.dp,
                            color = if (focused) VelvetFocusRing else VelvetFocusRingSoft.copy(alpha = 0.5f),
                            shape = shape,
                        ),
                )
            }
        }

        Text(
            text = "E${episode.episodeNumber} · ${episode.name}",
            color = if (focused || isSelected) VelvetFg else VelvetFg.copy(alpha = 0.92f),
            fontSize = 12.5.sp,
            fontWeight = FontWeight.SemiBold,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )

        if (boundedDescription.isNotBlank()) {
            Text(
                text = boundedDescription,
                color = VelvetSecondaryText.copy(alpha = 0.82f),
                fontSize = 11.sp,
                lineHeight = 15.sp,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
            )
        }
    }
}

private fun isHlsUrl(url: String): Boolean =
    url.contains("m3u8", ignoreCase = true) || url.contains("hls_", ignoreCase = true)

private fun formatRuntime(mins: Int): String =
    if (mins >= 60) "${mins / 60}h ${mins % 60}m" else "${mins}m"
