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
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.BringIntoViewSpec
import androidx.compose.foundation.gestures.LocalBringIntoViewSpec
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsFocusedAsState
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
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
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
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
import com.velvet.tv.theme.LocalVelvetAccentColor
import com.velvet.tv.theme.LocalVelvetReduceMotion
import com.velvet.tv.theme.LocalVelvetSurfaceTheme
import com.velvet.tv.theme.TvSafeMarginX
import com.velvet.tv.theme.TvSafeMarginY
import com.velvet.tv.theme.VelvetActivePillFill
import com.velvet.tv.theme.VelvetEaseOut
import com.velvet.tv.theme.VelvetElevated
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
import com.velvet.tv.theme.VelvetRed
import com.velvet.tv.theme.VelvetSecondaryFill
import com.velvet.tv.theme.VelvetSecondaryText
import com.velvet.tv.theme.VelvetStar
import com.velvet.tv.theme.surfaceCanvasColor
import com.velvet.tv.ui.components.LocalVelvetLogoLoader
import com.velvet.tv.ui.components.RegisterPrimaryContentFocus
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
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import java.util.Locale

private const val TAG_PLAYER = "VelvetPlayer"

private enum class DetailTab {
    Episodes,
    MoreLikeThis,
}

@OptIn(UnstableApi::class)
@kotlin.OptIn(ExperimentalTvMaterial3Api::class, ExperimentalFoundationApi::class)
@Composable
fun DetailScreen(
    bridge: VelvetCoreBridge,
    mediaType: String,
    mediaId: Long,
    onBack: () -> Unit,
    onPlayStream: (
        title: String,
        source: StreamSource,
        activeInfo: ActiveStreamInfo,
        allSources: List<StreamSource>,
        season: Int?,
        episode: Int?,
    ) -> Unit,
    onLaunchPendingPlayback: ((
        title: String,
        imdbId: String?,
        season: Int?,
        episode: Int?,
    ) -> Unit)? = null,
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
    val strings = LocalTvStrings.current
    val canvasColor = surfaceCanvasColor(LocalVelvetSurfaceTheme.current)
    val reduceMotion = LocalVelvetReduceMotion.current
    val accentColor = LocalVelvetAccentColor.current
    val detailCacheKey = "$mediaType:$mediaId"
    val initialCachedDetail = remember(detailCacheKey) {
        TvBrowseFeedCache.getDetail(detailCacheKey)
    }
    val initialSeason = remember(detailCacheKey, resumeSeason) {
        when {
            initialCachedDetail != null && initialCachedDetail.seasons.isNotEmpty() -> {
                resumeSeason?.takeIf { s -> initialCachedDetail.seasons.any { it.seasonNumber == s } }
                    ?: initialCachedDetail.seasons.first().seasonNumber
            }
            else -> resumeSeason ?: 1
        }
    }
    val initialCachedEpisodes = remember(detailCacheKey, initialSeason) {
        TvBrowseFeedCache.getEpisodes("$mediaId:$initialSeason").orEmpty()
    }
    var detail by remember(mediaType, mediaId) { mutableStateOf(initialCachedDetail) }
    var selectedSeason by remember(mediaType, mediaId) { mutableIntStateOf(initialSeason) }
    var episodes by remember(mediaType, mediaId) { mutableStateOf(initialCachedEpisodes) }
    var selectedEpisode by remember(mediaType, mediaId) {
        val targetEp = resumeEpisode?.takeIf { e ->
            initialSeason == resumeSeason && initialCachedEpisodes.any { it.episodeNumber == e }
        }
        mutableIntStateOf(targetEp ?: initialCachedEpisodes.firstOrNull()?.episodeNumber ?: 1)
    }
    var streams by remember(mediaType, mediaId) { mutableStateOf<List<StreamSource>>(emptyList()) }
    var streamsForKey by remember(mediaType, mediaId) { mutableStateOf<String?>(null) }
    var loadingStreams by remember(mediaType, mediaId) { mutableStateOf(false) }
    var startingStream by remember(mediaType, mediaId) { mutableStateOf(false) }
    var statusMessage by remember(mediaType, mediaId) { mutableStateOf<String?>(null) }
    var loadError by remember(mediaType, mediaId) { mutableStateOf<String?>(null) }
    var retryNonce by remember(mediaType, mediaId) { mutableIntStateOf(0) }
    var activeTab by remember(mediaType, mediaId) {
        val resolvedType = initialCachedDetail?.mediaType ?: mediaType
        mutableStateOf(if (resolvedType == "tv") DetailTab.Episodes else DetailTab.MoreLikeThis)
    }
    var showSeasonPicker by remember(mediaType, mediaId) { mutableStateOf(false) }
    var localReaction by remember(mediaType, mediaId, userReaction) { mutableStateOf(userReaction) }
    var extraCatalogRows by remember(mediaType, mediaId) {
        mutableStateOf<List<Pair<DetailCatalogRowSpec, List<MediaItem>>>>(emptyList())
    }
    var handedOffToPlayer by remember(mediaType, mediaId) { mutableStateOf(false) }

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

    // Live mutable focus flags read directly inside BringIntoViewSpec (zero stale capture!)
    val heroHasFocusState = remember(mediaType, mediaId) { mutableStateOf(true) }
    val trailerHasFocusState = remember(mediaType, mediaId) { mutableStateOf(false) }

    val primaryCtaFocus = remember { FocusRequester() }
    val retryFocusRequester = remember { FocusRequester() }
    val trailerStopFocus = remember { FocusRequester() }
    val seasonTriggerFocus = remember { FocusRequester() }
    val listState = rememberLazyListState()
    val defaultBringIntoViewSpec = LocalBringIntoViewSpec.current
    val heroLockedBringIntoViewSpec = remember(defaultBringIntoViewSpec, heroHasFocusState, trailerHasFocusState) {
        object : BringIntoViewSpec {
            override fun calculateScrollDistance(
                offset: Float,
                size: Float,
                containerSize: Float,
            ): Float = if (heroHasFocusState.value || trailerHasFocusState.value) {
                0f
            } else {
                defaultBringIntoViewSpec.calculateScrollDistance(offset, size, containerSize)
            }
        }
    }

    fun snapHeroToTop(isTrailer: Boolean = false) {
        if (isTrailer) {
            trailerHasFocusState.value = true
        } else {
            heroHasFocusState.value = true
        }
        scope.launch {
            if (listState.firstVisibleItemIndex != 0 || listState.firstVisibleItemScrollOffset != 0) {
                if (reduceMotion) {
                    listState.scrollToItem(0, 0)
                } else {
                    listState.animateScrollToItem(0, 0)
                }
            }
            withFrameNanos { }
            if (listState.firstVisibleItemIndex != 0 || listState.firstVisibleItemScrollOffset != 0) {
                listState.scrollToItem(0, 0)
            }
        }
    }

    LaunchedEffect(mediaType, mediaId, retryNonce) {
        statusMessage = null
        loadError = null
        resolvedTrailer = null
        trailerHasFirstFrame = false
        trailerFailed = false
        trailerStoppedByUser = false
        trailerPaused = false
        trailerMuted = true
        logoLoadFailed = false
        fetchedLogoUrl = null
        hadTrailerActive = false

        val cached = TvBrowseFeedCache.getDetail(detailCacheKey)
        if (cached != null && retryNonce == 0) {
            detail = cached
            activeTab = if (cached.mediaType == "tv") DetailTab.Episodes else DetailTab.MoreLikeThis
            if (cached.seasons.isNotEmpty()) {
                val targetSeason = resumeSeason?.takeIf { s -> cached.seasons.any { it.seasonNumber == s } }
                selectedSeason = targetSeason ?: cached.seasons.first().seasonNumber
            }
            return@LaunchedEffect
        }

        val maxAttempts = if (detail == null) 2 else 1
        var loaded: MediaDetail? = null
        var lastError: Exception? = null
        for (attempt in 1..maxAttempts) {
            try {
                loaded = bridge.getMediaDetail(mediaType, mediaId)
                lastError = null
                break
            } catch (ce: CancellationException) {
                throw ce
            } catch (err: Exception) {
                lastError = err
                if (attempt < maxAttempts) {
                    delay(400L)
                }
            }
        }
        if (loaded != null) {
            TvBrowseFeedCache.putDetail(detailCacheKey, loaded)
            detail = loaded
            loadError = null
            activeTab = if (loaded.mediaType == "tv") DetailTab.Episodes else DetailTab.MoreLikeThis
            if (loaded.seasons.isNotEmpty()) {
                val targetSeason = resumeSeason?.takeIf { s -> loaded.seasons.any { it.seasonNumber == s } }
                selectedSeason = targetSeason ?: loaded.seasons.first().seasonNumber
            }
        } else if (detail == null) {
            val msg = lastError?.message?.takeIf { it.isNotBlank() } ?: "Failed to load details"
            loadError = msg
            statusMessage = msg
        }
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
            val epCacheKey = "${current.id}:$selectedSeason"
            val cachedEps = TvBrowseFeedCache.getEpisodes(epCacheKey)
            if (!cachedEps.isNullOrEmpty()) {
                episodes = cachedEps
                val targetEp = resumeEpisode?.takeIf { e -> selectedSeason == resumeSeason && cachedEps.any { it.episodeNumber == e } }
                selectedEpisode = targetEp ?: cachedEps.firstOrNull()?.episodeNumber ?: 1
                return@LaunchedEffect
            }
            try {
                val eps = bridge.getSeasonEpisodes(current.id, selectedSeason)
                if (eps.isNotEmpty()) {
                    TvBrowseFeedCache.putEpisodes(epCacheKey, eps)
                }
                episodes = eps
                val targetEp = resumeEpisode?.takeIf { e -> selectedSeason == resumeSeason && eps.any { it.episodeNumber == e } }
                selectedEpisode = targetEp ?: eps.firstOrNull()?.episodeNumber ?: 1
            } catch (ce: CancellationException) {
                throw ce
            } catch (err: Exception) {
                statusMessage = err.message ?: "Failed to load episodes"
            }
        }
    }

    // Background stream preloader — warms sources & top candidate on Detail open / episode switch
    val currentDetail = detail
    val activePreloadSeason = if (currentDetail?.mediaType == "tv") selectedSeason else null
    val activePreloadEpisode = if (currentDetail?.mediaType == "tv") selectedEpisode else null
    val activePreloadKey = currentDetail?.let { d ->
        bridge.makePreloadKey(d.mediaType, d.id, activePreloadSeason, activePreloadEpisode)
    }

    LaunchedEffect(currentDetail?.id, currentDetail?.imdbId, activePreloadSeason, activePreloadEpisode, settings.useCdnFirst) {
        val d = currentDetail ?: return@LaunchedEffect
        if (handedOffToPlayer) return@LaunchedEffect
        bridge.preloadMedia(
            mediaType = d.mediaType,
            id = d.id,
            imdbId = d.imdbId,
            title = d.title,
            year = d.year.orEmpty(),
            season = activePreloadSeason,
            episode = activePreloadEpisode,
            preferCdn = settings.useCdnFirst,
        )
    }

    DisposableEffect(mediaType, mediaId) {
        onDispose {
            if (!handedOffToPlayer) {
                bridge.cancelPreload()
            }
        }
    }

    LaunchedEffect(detail?.id, detail?.imdbId, selectedSeason, selectedEpisode) {
        val current = detail ?: return@LaunchedEffect
        val reqSeason = if (current.mediaType == "tv") selectedSeason else null
        val reqEpisode = if (current.mediaType == "tv") selectedEpisode else null
        val key = bridge.makePreloadKey(
            current.mediaType,
            current.id,
            reqSeason,
            reqEpisode,
        )
        if (streamsForKey != key) {
            streams = emptyList()
            streamsForKey = null
        }
        val preloaded = bridge.getPreloadedSources(key)
        if (!preloaded.isNullOrEmpty()) {
            streams = preloaded
            streamsForKey = key
            loadingStreams = false
            return@LaunchedEffect
        }
        val imdbId = current.imdbId ?: return@LaunchedEffect
        loadingStreams = true
        runCatching {
            bridge.resolveStreams(
                mediaType = current.mediaType,
                imdbId = imdbId,
                season = reqSeason,
                episode = reqEpisode,
                title = current.title,
                year = current.year.orEmpty(),
                tmdbId = current.id,
            )
        }.onSuccess { resolved ->
            val currentSeason = if (current.mediaType == "tv") selectedSeason else null
            val currentEpisode = if (current.mediaType == "tv") selectedEpisode else null
            if (bridge.makePreloadKey(current.mediaType, current.id, currentSeason, currentEpisode) == key) {
                streams = resolved
                streamsForKey = key
            }
        }.onFailure { err ->
            if (err is kotlinx.coroutines.CancellationException) throw err
            statusMessage = err.message
        }
        val currentSeason = if (current.mediaType == "tv") selectedSeason else null
        val currentEpisode = if (current.mediaType == "tv") selectedEpisode else null
        if (bridge.makePreloadKey(current.mediaType, current.id, currentSeason, currentEpisode) == key) {
            loadingStreams = false
        }
    }

    // Paired, genre-accurate detail catalog rails fetched concurrently (Similar, Primary Genre / Anime, Secondary Genre, Top Rated)
    LaunchedEffect(detail?.id, detail?.mediaType, detail?.genres, detail?.studios, detail?.originalLanguage) {
        val current = detail ?: return@LaunchedEffect
        val specs = buildDetailCatalogRowSpecs(current)
        if (specs.isEmpty()) {
            extraCatalogRows = emptyList()
            return@LaunchedEffect
        }
        val fetched = coroutineScope {
            specs.map { spec ->
                async {
                    val items = runCatching { bridge.getCategoryFeed(spec.categoryKey) }
                        .onFailure { err ->
                            if (err is kotlinx.coroutines.CancellationException) throw err
                        }
                        .getOrDefault(emptyList())
                    spec to items
                }
            }.awaitAll()
        }
        extraCatalogRows = fetched.filter { it.second.isNotEmpty() }
    }

    LaunchedEffect(mediaType, mediaId, detail != null) {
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
        logoUrl = d.logoUrl,
        releaseDate = d.releaseDate,
        year = d.year,
        rating = d.rating,
        voteCount = d.voteCount,
    )

    fun launchBestOrSource(source: StreamSource?, epNumber: Int? = null) {
        val current = detail ?: return
        if (startingStream) return
        val isTvMedia = current.mediaType == "tv"
        val targetSeason = if (isTvMedia) selectedSeason else null
        val targetEp = if (isTvMedia) (epNumber ?: selectedEpisode) else null
        val displayTitle = if (isTvMedia && targetSeason != null && targetEp != null) {
            "${current.title} • S%02dE%02d".format(targetSeason, targetEp)
        } else {
            current.title
        }
        val key = bridge.makePreloadKey(
            current.mediaType,
            current.id,
            targetSeason,
            targetEp,
        )
        trailerPlayer?.pause()
        if (source == null) {
            val consumed = bridge.consumePreloadedStream(key)
            if (consumed != null) {
                val (preloadedSource, preloadedActive) = consumed
                val availableSources = bridge.getPreloadedSources(key).takeIf { !it.isNullOrEmpty() }
                    ?: streams.takeIf { streamsForKey == key }.orEmpty()
                Log.i(TAG_PLAYER, "Detail launch preloaded=true key=$key title=$displayTitle")
                handedOffToPlayer = true
                startingStream = false
                onPlayStream(displayTitle, preloadedSource, preloadedActive, availableSources, targetSeason, targetEp)
                return
            }
            if (onLaunchPendingPlayback != null) {
                Log.i(TAG_PLAYER, "Detail launch pending=true key=$key title=$displayTitle")
                handedOffToPlayer = true
                startingStream = false
                onLaunchPendingPlayback(displayTitle, current.imdbId, targetSeason, targetEp)
                return
            }
        }
        scope.launch {
            startingStream = true
            statusMessage = null
            try {
                val resolvedList = when {
                    !bridge.getPreloadedSources(key).isNullOrEmpty() -> bridge.getPreloadedSources(key).orEmpty()
                    streamsForKey == key && streams.isNotEmpty() -> streams
                    !current.imdbId.isNullOrBlank() -> {
                        try {
                            bridge.resolveStreams(
                                mediaType = current.mediaType,
                                imdbId = current.imdbId,
                                season = targetSeason,
                                episode = targetEp,
                                title = current.title,
                                year = current.year.orEmpty(),
                                tmdbId = current.id,
                            ).also { fresh ->
                                if (fresh.isNotEmpty()) {
                                    streams = fresh
                                    streamsForKey = key
                                }
                            }
                        } catch (ce: CancellationException) {
                            throw ce
                        } catch (_: Exception) {
                            emptyList()
                        }
                    }
                    else -> emptyList()
                }
                val chosen = source ?: bridge.pickBest4kHdrStream(resolvedList, preferCdn = settings.useCdnFirst)
                if (chosen == null) {
                    statusMessage = strings.detailNoSources
                    return@launch
                }
                try {
                    val active = bridge.startStream(chosen)
                    Log.i(TAG_PLAYER, "Detail launch preloaded=false key=$key title=$displayTitle")
                    handedOffToPlayer = true
                    onPlayStream(displayTitle, chosen, active, resolvedList.ifEmpty { listOf(chosen) }, targetSeason, targetEp)
                } catch (ce: CancellationException) {
                    throw ce
                } catch (err: Exception) {
                    statusMessage = "Stream start failed: ${err.message}"
                }
            } finally {
                startingStream = false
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
            .background(canvasColor),
    ) {
        val current = detail
        if (current == null) {
            val errorMsg = loadError
            if (errorMsg != null) {
                RegisterPrimaryContentFocus(retryFocusRequester)
                LaunchedEffect(errorMsg, retryNonce) {
                    withFrameNanos { }
                    runCatching { retryFocusRequester.requestFocus() }
                }
                Box(
                    modifier = Modifier
                        .fillMaxSize()
                        .padding(
                            start = VelvetFullBleedStart,
                            end = TvSafeMarginX,
                            top = TvSafeMarginY,
                            bottom = TvSafeMarginY,
                        ),
                    contentAlignment = Alignment.Center,
                ) {
                    Column(
                        modifier = Modifier
                            .widthIn(max = 460.dp)
                            .clip(RoundedCornerShape(14.dp))
                            .background(VelvetElevated)
                            .border(1.dp, VelvetFg.copy(alpha = 0.08f), RoundedCornerShape(14.dp))
                            .padding(horizontal = 28.dp, vertical = 24.dp),
                        horizontalAlignment = Alignment.CenterHorizontally,
                        verticalArrangement = Arrangement.spacedBy(12.dp),
                    ) {
                        Text(
                            text = "Couldn't load details",
                            color = VelvetFg,
                            fontSize = 18.sp,
                            fontWeight = FontWeight.SemiBold,
                        )
                        Text(
                            text = errorMsg,
                            color = VelvetSecondaryText,
                            fontSize = 13.sp,
                            lineHeight = 18.sp,
                            maxLines = 3,
                            overflow = TextOverflow.Ellipsis,
                        )
                        Row(
                            horizontalArrangement = Arrangement.spacedBy(10.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            VelvetPrimaryPill(
                                label = "Retry",
                                icon = VelvetIcons.Refresh,
                                onClick = {
                                    loadError = null
                                    statusMessage = null
                                    retryNonce++
                                },
                                modifier = Modifier.focusRequester(retryFocusRequester),
                            )
                            VelvetSecondaryPill(
                                label = "Back",
                                icon = VelvetIcons.ArrowLeft,
                                onClick = onBack,
                            )
                        }
                    }
                }
                return@Box
            }
            Column(
                modifier = Modifier
                    .fillMaxSize()
                    .padding(vertical = TvSafeMarginY),
                verticalArrangement = Arrangement.spacedBy(20.dp),
            ) {
                VelvetSkeletonHero(
                    modifier = Modifier.fillMaxWidth(),
                    startPadding = VelvetFullBleedStart,
                )
                VelvetSkeletonRow(
                    cardWidth = 224.dp,
                    cardHeight = 126.dp,
                    count = 4,
                    startPadding = VelvetFullBleedStart,
                )
            }
            return@Box
        }
        RegisterPrimaryContentFocus(primaryCtaFocus)

        val bestStream = remember(streams, streamsForKey, activePreloadKey, settings.useCdnFirst) {
            if (streamsForKey == activePreloadKey) {
                bridge.pickBest4kHdrStream(streams, preferCdn = settings.useCdnFirst)
            } else {
                null
            }
        }
        val isTv = current.mediaType == "tv"
        val preloadedReady = activePreloadKey?.let { !bridge.getPreloadedSources(it).isNullOrEmpty() } == true
        val videoAlpha by animateFloatAsState(
            targetValue = if (trailerActive) 1f else 0f,
            animationSpec = tween(if (reduceMotion) 0 else 420, easing = VelvetEaseOut),
            label = "trailerCrossfade",
        )
        val heroChromeAlpha by animateFloatAsState(
            targetValue = if (trailerActive) 0f else 1f,
            animationSpec = tween(if (reduceMotion) 0 else 320, easing = VelvetEaseOut),
            label = "heroChromeAlpha",
        )
        val trailerControlsAlpha by animateFloatAsState(
            targetValue = if (trailerActive) 1f else 0f,
            animationSpec = tween(if (reduceMotion) 0 else 320, easing = VelvetEaseOut),
            label = "trailerControlsAlpha",
        )
        val clampUpKey = Modifier.onPreviewKeyEvent { event ->
            (event.type == KeyEventType.KeyDown || event.type == KeyEventType.KeyUp) && event.key == Key.DirectionUp
        }
        val heroButtonFocusModifier = Modifier.onFocusChanged { focusState ->
            if (focusState.isFocused) snapHeroToTop(isTrailer = false)
        }
        val trailerButtonFocusModifier = Modifier.onFocusChanged { focusState ->
            if (focusState.isFocused) snapHeroToTop(isTrailer = true)
        }

        // Deduplicated PC-parity rail item lists
        val collectionItemsDedup = remember(current.collectionItems, current.id, current.mediaType) {
            val seen = mutableSetOf(current.mediaType to current.id)
            current.collectionItems.filter { seen.add(it.mediaType to it.id) }
        }
        val recommendationsDedup = remember(current.recommendations, collectionItemsDedup, current.id, current.mediaType) {
            val seen = mutableSetOf(current.mediaType to current.id)
            collectionItemsDedup.forEach { seen.add(it.mediaType to it.id) }
            current.recommendations.filter { seen.add(it.mediaType to it.id) }
                .ifEmpty {
                    val selfOnly = mutableSetOf(current.mediaType to current.id)
                    current.recommendations.filter { selfOnly.add(it.mediaType to it.id) }
                }
        }
        val dedupedExtraRows = remember(extraCatalogRows, collectionItemsDedup, recommendationsDedup, current.id, current.mediaType) {
            val seen = mutableSetOf(current.mediaType to current.id).apply {
                collectionItemsDedup.forEach { add(it.mediaType to it.id) }
                recommendationsDedup.forEach { add(it.mediaType to it.id) }
            }
            extraCatalogRows.mapNotNull { (spec, rawItems) ->
                val unique = rawItems.filter { seen.add(it.mediaType to it.id) }.take(20)
                if (unique.isEmpty()) null else spec to unique
            }
        }

        CompositionLocalProvider(LocalBringIntoViewSpec provides heroLockedBringIntoViewSpec) {
        LazyColumn(
            state = listState,
            modifier = Modifier
                .fillMaxSize()
                .velvetBlockFocusWhen(showSeasonPicker),
            contentPadding = PaddingValues(bottom = 52.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            // Uncluttered Netflix-style 16:9 hero stage blended smoothly to canvasColor at the bottom
            item(key = "hero") {
                Box(
                    modifier = Modifier
                        .fillMaxWidth()
                        .height(386.dp)
                        .clipToBounds()
                        .background(canvasColor)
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

                    // Feathered cinema gradients fading smoothly to canvasColor
                    Box(
                        modifier = Modifier
                            .fillMaxSize()
                            .background(
                                Brush.horizontalGradient(
                                    colorStops = arrayOf(
                                        0.0f to canvasColor.copy(alpha = 0.60f),
                                        0.38f to canvasColor.copy(alpha = 0.34f),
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
                                        0.0f to canvasColor.copy(alpha = 0.16f),
                                        0.55f to canvasColor.copy(alpha = 0.24f),
                                        0.82f to canvasColor.copy(alpha = 0.78f),
                                        1.0f to canvasColor,
                                    ),
                                ),
                            ),
                    )

                    // Hero lower-left: ONLY title/logo + primary action buttons (fades out cleanly in trailer mode)
                    Column(
                        modifier = Modifier
                            .align(Alignment.BottomStart)
                            .fillMaxWidth()
                            .padding(start = VelvetFullBleedStart, end = TvSafeMarginX, top = 16.dp, bottom = 16.dp)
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
                                        snapHeroToTop(isTrailer = false)
                                    } else {
                                        heroHasFocusState.value = false
                                    }
                                },
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            val playLabel = when {
                                startingStream -> strings.detailStarting
                                isTv && resumeSeason != null && resumeEpisode != null ->
                                    "${strings.detailResume} S$resumeSeason:E$resumeEpisode"
                                resumeProgressFraction > 0.02f -> strings.detailResume
                                else -> strings.detailPlay
                            }
                            VelvetPrimaryPill(
                                label = playLabel,
                                icon = VelvetIcons.Play,
                                enabled = !startingStream && (bestStream != null || preloadedReady || loadingStreams || (onLaunchPendingPlayback != null && !current.imdbId.isNullOrBlank())),
                                onClick = {
                                    if (settings.playBehavior == "ask_source" && onOpenSources != null) {
                                        trailerPlayer?.pause()
                                        val displayTitle = if (isTv) {
                                            "${current.title} • S%02dE%02d".format(selectedSeason, selectedEpisode)
                                        } else {
                                            current.title
                                        }
                                        val sourceList = activePreloadKey?.let { bridge.getPreloadedSources(it) }
                                            .takeIf { !it.isNullOrEmpty() }
                                            ?: streams.takeIf { streamsForKey == activePreloadKey }.orEmpty()
                                        onOpenSources(
                                            displayTitle,
                                            sourceList,
                                            if (isTv) selectedSeason else null,
                                            if (isTv) selectedEpisode else null,
                                        )
                                    } else {
                                        launchBestOrSource(source = null)
                                    }
                                },
                                modifier = Modifier
                                    .focusRequester(primaryCtaFocus)
                                    .then(heroButtonFocusModifier),
                            )

                            if (onToggleMyList != null) {
                                VelvetSecondaryPill(
                                    label = if (inMyList) strings.heroInMyList else strings.heroMyList,
                                    icon = if (inMyList) VelvetIcons.Check else VelvetIcons.MyList,
                                    active = inMyList,
                                    onClick = { onToggleMyList(detailAsMediaItem(current)) },
                                    modifier = heroButtonFocusModifier,
                                )
                            }

                            ReactionIconButton(
                                icon = VelvetIcons.Heart,
                                contentDescription = strings.detailLove,
                                active = localReaction == UserReaction.LOVE,
                                accentColor = accentColor,
                                reduceMotion = reduceMotion,
                                onClick = { toggleReaction(UserReaction.LOVE) },
                                modifier = heroButtonFocusModifier,
                            )
                            ReactionIconButton(
                                icon = VelvetIcons.ThumbUp,
                                contentDescription = strings.detailLike,
                                active = localReaction == UserReaction.LIKE,
                                accentColor = accentColor,
                                reduceMotion = reduceMotion,
                                onClick = { toggleReaction(UserReaction.LIKE) },
                                modifier = heroButtonFocusModifier,
                            )
                            ReactionIconButton(
                                icon = VelvetIcons.ThumbDown,
                                contentDescription = strings.detailDislike,
                                active = localReaction == UserReaction.DISLIKE,
                                accentColor = accentColor,
                                reduceMotion = reduceMotion,
                                onClick = { toggleReaction(UserReaction.DISLIKE) },
                                modifier = heroButtonFocusModifier,
                            )

                            if (onOpenSources != null && settings.showSourcesInDetail) {
                                VelvetSecondaryPill(
                                    label = strings.detailSources,
                                    icon = VelvetIcons.Sources,
                                    onClick = {
                                        trailerPlayer?.pause()
                                        val reqSeason = if (isTv) selectedSeason else null
                                        val reqEp = if (isTv) selectedEpisode else null
                                        val displayTitle = if (isTv) {
                                            "${current.title} • S%02dE%02d".format(selectedSeason, selectedEpisode)
                                        } else {
                                            current.title
                                        }
                                        val key = bridge.makePreloadKey(current.mediaType, current.id, reqSeason, reqEp)
                                        val cachedList = bridge.getPreloadedSources(key)
                                            .takeIf { !it.isNullOrEmpty() }
                                            ?: streams.takeIf { streamsForKey == key && it.isNotEmpty() }
                                        if (cachedList != null) {
                                            onOpenSources(displayTitle, cachedList, reqSeason, reqEp)
                                        } else if (!current.imdbId.isNullOrBlank()) {
                                            scope.launch {
                                                loadingStreams = true
                                                val fresh = runCatching {
                                                    bridge.resolveStreams(
                                                        mediaType = current.mediaType,
                                                        imdbId = current.imdbId,
                                                        season = reqSeason,
                                                        episode = reqEp,
                                                        title = current.title,
                                                        year = current.year.orEmpty(),
                                                        tmdbId = current.id,
                                                    )
                                                }.onFailure { err ->
                                                    if (err is kotlinx.coroutines.CancellationException) throw err
                                                }.getOrDefault(emptyList())
                                                loadingStreams = false
                                                streams = fresh
                                                streamsForKey = key
                                                onOpenSources(displayTitle, fresh, reqSeason, reqEp)
                                            }
                                        } else {
                                            onOpenSources(displayTitle, emptyList(), reqSeason, reqEp)
                                        }
                                    },
                                    modifier = heroButtonFocusModifier,
                                )
                            }
                        }
                    }

                    // Minimal trailer mode controls (lower-left Stop/Pause, lower-right Mute/Unmute)
                    Row(
                        modifier = Modifier
                            .align(Alignment.BottomStart)
                            .fillMaxWidth()
                            .padding(start = VelvetFullBleedStart, end = TvSafeMarginX, top = 16.dp, bottom = 16.dp)
                            .graphicsLayer { alpha = trailerControlsAlpha }
                            .velvetBlockFocusWhen(!trailerActive)
                            .then(clampUpKey)
                            .onFocusChanged { focusState ->
                                if (focusState.hasFocus) {
                                    snapHeroToTop(isTrailer = true)
                                } else {
                                    trailerHasFocusState.value = false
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
                                label = strings.detailStopTrailer,
                                icon = VelvetIcons.Close,
                                onClick = { stopTrailer() },
                                modifier = Modifier
                                    .focusRequester(trailerStopFocus)
                                    .then(trailerButtonFocusModifier),
                            )
                            VelvetSecondaryPill(
                                label = if (trailerPaused) strings.detailResume else strings.detailPause,
                                icon = if (trailerPaused) VelvetIcons.Play else VelvetIcons.Pause,
                                onClick = { trailerPaused = !trailerPaused },
                                modifier = trailerButtonFocusModifier,
                            )
                        }

                        VelvetSecondaryPill(
                            label = if (trailerMuted) strings.detailMute else strings.detailUnmute,
                            icon = if (trailerMuted) VelvetIcons.VolumeMute else VelvetIcons.Volume,
                            active = !trailerMuted,
                            onClick = { trailerMuted = !trailerMuted },
                            modifier = trailerButtonFocusModifier,
                        )
                    }
                }
            }

            // Balanced Netflix 2-Column Metadata Layout cleanly BELOW the hero (opaque canvas prevents trailer bleed)
            item(key = "details_meta") {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .zIndex(1f)
                        .background(canvasColor)
                        .padding(start = VelvetFullBleedStart, end = TvSafeMarginX),
                    horizontalArrangement = Arrangement.spacedBy(32.dp),
                    verticalAlignment = Alignment.Top,
                ) {
                    // Left column (~54%): rating, match %, year, runtime/seasons, quality + tagline + wrapped synopsis
                    Column(
                        modifier = Modifier.weight(0.54f),
                        verticalArrangement = Arrangement.spacedBy(6.dp),
                    ) {
                        Row(
                            horizontalArrangement = Arrangement.spacedBy(10.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            val imdbLabel = when {
                                settings.showImdbBadge && !current.imdbRating.isNullOrBlank() -> {
                                    "IMDb ${current.imdbRating}"
                                }
                                settings.showImdbBadge && settings.showTmdbBadge && current.rating > 0.0 -> {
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
                                    add("${current.seasons.size} ${if (current.seasons.size == 1) strings.detailSeason else "${strings.detailSeason}s"}")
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
                            )
                        }

                        val fullOverview = remember(current.overview) {
                            current.overview.trim()
                        }
                        if (fullOverview.isNotBlank()) {
                            Text(
                                text = fullOverview,
                                color = VelvetSecondaryText,
                                fontSize = 13.sp,
                                lineHeight = 18.sp,
                            )
                        }

                        if (!statusMessage.isNullOrBlank()) {
                            Text(
                                text = statusMessage.orEmpty(),
                                color = VelvetMuted,
                                fontSize = 11.5.sp,
                            )
                        }
                    }

                    // Right column (~46%): Genres, Starring / Cast, Director / Creator, Studios
                    Column(
                        modifier = Modifier
                            .weight(0.46f)
                            .padding(top = 2.dp),
                        verticalArrangement = Arrangement.spacedBy(5.dp),
                    ) {
                        if (current.genres.isNotEmpty()) {
                            DetailMetadataLine(
                                label = strings.detailGenres,
                                value = current.genres.take(5).joinToString(", "),
                            )
                        }
                        if (current.cast.isNotEmpty()) {
                            DetailMetadataLine(
                                label = strings.detailStarring,
                                value = current.cast.take(6).joinToString(", ") { it.name },
                            )
                        }
                        if (current.directors.isNotEmpty()) {
                            DetailMetadataLine(
                                label = if (isTv) strings.detailCreator else strings.detailDirector,
                                value = current.directors.take(4).joinToString(", "),
                            )
                        }
                        if (current.studios.isNotEmpty()) {
                            DetailMetadataLine(
                                label = strings.detailStudio,
                                value = current.studios.take(4).joinToString(", "),
                            )
                        }
                    }
                }
            }

            // Tabs left + Season selector flush RIGHT (zero underlines!)
            item(key = "tabs_bar") {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(start = VelvetFullBleedStart, end = TvSafeMarginX, top = 18.dp, bottom = 4.dp),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Row(
                        horizontalArrangement = Arrangement.spacedBy(12.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        if (isTv) {
                            DetailTabButton(
                                label = strings.detailEpisodes,
                                selected = activeTab == DetailTab.Episodes,
                                onClick = { activeTab = DetailTab.Episodes },
                            )
                        }
                        DetailTabButton(
                            label = strings.detailMoreLikeThis,
                            selected = activeTab == DetailTab.MoreLikeThis,
                            onClick = { activeTab = DetailTab.MoreLikeThis },
                        )
                    }

                    if (isTv && current.seasons.isNotEmpty()) {
                        VelvetSecondaryPill(
                            label = strings.formatSeason(selectedSeason),
                            icon = VelvetIcons.ChevronDown,
                            onClick = { showSeasonPicker = true },
                            modifier = Modifier.focusRequester(seasonTriggerFocus),
                        )
                    }
                }
            }

            // Horizontal 16:9 Episodes strip OR More Like This row (10.dp vertical breathing room)
            item(key = "tab_content") {
                if (activeTab == DetailTab.Episodes && isTv) {
                    LazyRow(
                        contentPadding = PaddingValues(start = VelvetFullBleedStart, end = TvSafeMarginX, top = 10.dp, bottom = 10.dp),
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
                                reduceMotion = reduceMotion,
                                accentColor = accentColor,
                                onFocusDwell = {
                                    bridge.preloadMedia(
                                        mediaType = current.mediaType,
                                        id = current.id,
                                        imdbId = current.imdbId,
                                        title = current.title,
                                        year = current.year.orEmpty(),
                                        season = selectedSeason,
                                        episode = ep.episodeNumber,
                                        preferCdn = settings.useCdnFirst,
                                    )
                                },
                                onClick = {
                                    launchBestOrSource(source = null, epNumber = ep.episodeNumber)
                                    selectedEpisode = ep.episodeNumber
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
                    DetailMediaRailRow(
                        items = recommendationsDedup,
                        onOpenDetail = onOpenDetail,
                        onContextMenu = onContextMenu,
                    )
                }
            }

            // PC-parity Franchise / Collection row: "From <collectionName>"
            if (collectionItemsDedup.isNotEmpty()) {
                item(key = "collection_franchise_row") {
                    val collectionLabel = current.collectionName
                        ?.trim()
                        ?.takeIf { it.isNotEmpty() }
                        ?: current.title
                    Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                        Text(
                            text = strings.formatFromCollection(collectionLabel),
                            color = VelvetFg,
                            fontSize = 15.sp,
                            fontWeight = FontWeight.SemiBold,
                            modifier = Modifier.padding(start = VelvetFullBleedStart, end = TvSafeMarginX),
                        )
                        DetailMediaRailRow(
                            items = collectionItemsDedup,
                            onOpenDetail = onOpenDetail,
                            onContextMenu = onContextMenu,
                        )
                    }
                }
            }

            // Also surface More Like This row cleanly below Episodes for series
            if (isTv && activeTab == DetailTab.Episodes && recommendationsDedup.isNotEmpty()) {
                item(key = "more_like_this_below") {
                    Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                        Text(
                            text = strings.detailMoreLikeThis,
                            color = VelvetFg,
                            fontSize = 15.sp,
                            fontWeight = FontWeight.SemiBold,
                            modifier = Modifier.padding(start = VelvetFullBleedStart, end = TvSafeMarginX),
                        )
                        DetailMediaRailRow(
                            items = recommendationsDedup,
                            onOpenDetail = onOpenDetail,
                            onContextMenu = onContextMenu,
                        )
                    }
                }
            }

            // Additional accurate genre / similar / top-rated catalog rails (deduped sequentially)
            items(
                items = dedupedExtraRows,
                key = { (spec, _) -> "detail_extra_${spec.categoryKey}" },
            ) { (spec, rowItems) ->
                Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    Text(
                        text = spec.title,
                        color = VelvetFg,
                        fontSize = 15.sp,
                        fontWeight = FontWeight.SemiBold,
                        modifier = Modifier.padding(start = VelvetFullBleedStart, end = TvSafeMarginX),
                    )
                    DetailMediaRailRow(
                        items = rowItems,
                        onOpenDetail = onOpenDetail,
                        onContextMenu = onContextMenu,
                    )
                }
            }
        }
        }

        // Translucent blurred-glass Season picker modal (replaces mouse dropdown!)
        val seasonOptions = remember(current.seasons, strings) {
            current.seasons.map { s ->
                VelvetPickerOption(
                    value = s.seasonNumber,
                    label = strings.formatSeason(s.seasonNumber),
                    subtitle = if (s.episodeCount > 0) "${s.episodeCount} ${strings.detailEpisodes.lowercase()}" else null,
                )
            }
        }
        VelvetTvPickerModal(
            visible = showSeasonPicker,
            title = strings.detailSeason,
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
private fun DetailMetadataLine(
    label: String,
    value: String,
) {
    Text(
        text = buildAnnotatedString {
            withStyle(SpanStyle(color = VelvetMuted, fontWeight = FontWeight.Medium)) {
                append("$label: ")
            }
            withStyle(SpanStyle(color = VelvetFg.copy(alpha = 0.88f), fontWeight = FontWeight.Normal)) {
                append(value)
            }
        },
        fontSize = 11.5.sp,
        lineHeight = 16.5.sp,
        maxLines = 2,
        overflow = TextOverflow.Ellipsis,
    )
}

@Composable
private fun DetailMediaRailRow(
    items: List<MediaItem>,
    onOpenDetail: ((MediaItem) -> Unit)?,
    onContextMenu: ((ContextMenuTarget) -> Unit)?,
) {
    LazyRow(
        contentPadding = PaddingValues(start = VelvetFullBleedStart, end = TvSafeMarginX, top = 10.dp, bottom = 10.dp),
        horizontalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        items(items, key = { "${it.mediaType}-${it.id}" }) { rec ->
            VelvetMediaCard(
                imageUrl = rec.backdropUrl ?: rec.posterUrl,
                title = rec.title,
                mediaType = rec.mediaType,
                mediaId = rec.id,
                logoUrl = rec.logoUrl,
                showTitleOverlay = true,
                width = 216.dp,
                height = 122.dp,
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

@Composable
private fun ReactionIconButton(
    icon: ImageVector,
    contentDescription: String,
    active: Boolean,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    accentColor: Color = VelvetFocusRing,
    reduceMotion: Boolean = false,
) {
    val interactionSource = remember { MutableInteractionSource() }
    val focused by interactionSource.collectIsFocusedAsState()
    val pressed by interactionSource.collectIsPressedAsState()
    val dur = if (reduceMotion) 0 else VelvetFocusDurationMs
    val scale by animateFloatAsState(
        targetValue = when {
            pressed -> 0.97f
            focused -> VelvetFocusScale
            else -> 1f
        },
        animationSpec = tween(dur, easing = VelvetEaseOut),
        label = "reactionScale",
    )
    val bg by animateColorAsState(
        targetValue = when {
            focused -> VelvetFocusFill
            active -> VelvetActivePillFill
            else -> VelvetSecondaryFill
        },
        animationSpec = tween(dur, easing = VelvetEaseOut),
        label = "reactionBg",
    )
    val shape = RoundedCornerShape(ButtonRadius)
    val ringColor = if (accentColor != VelvetFg) accentColor.copy(alpha = 0.90f) else VelvetFocusRing

    Box(
        contentAlignment = Alignment.Center,
        modifier = modifier
            .size(38.dp)
            .graphicsLayer {
                scaleX = scale
                scaleY = scale
            }
            .clip(shape)
            .background(bg)
            .then(
                when {
                    focused -> Modifier.border(VelvetFocusBorderWidth, ringColor, shape)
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

    Box(
        modifier = Modifier
            .clip(shape)
            .background(if (focused) VelvetFocusFill else Color.Transparent)
            .clickable(interactionSource = interactionSource, indication = null, onClick = onClick)
            .padding(horizontal = 12.dp, vertical = 7.dp),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            text = label,
            color = if (selected || focused) VelvetFg else VelvetMuted,
            fontSize = 14.5.sp,
            fontWeight = if (selected || focused) FontWeight.Bold else FontWeight.Medium,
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
    onFocusDwell: (() -> Unit)? = null,
    reduceMotion: Boolean = false,
    accentColor: Color = VelvetFocusRing,
) {
    val interactionSource = remember { MutableInteractionSource() }
    val focused by interactionSource.collectIsFocusedAsState()
    LaunchedEffect(focused, episode.episodeNumber) {
        if (focused && onFocusDwell != null) {
            delay(450L)
            onFocusDwell()
        }
    }
    val scale by animateFloatAsState(
        targetValue = if (focused) VelvetFocusScale else 1f,
        animationSpec = tween(if (reduceMotion) 0 else VelvetFocusDurationMs, easing = VelvetEaseOut),
        label = "epCardScale",
    )
    val shape = RoundedCornerShape(CardRadius)
    val ringColor = if (accentColor != VelvetFg) accentColor.copy(alpha = 0.90f) else VelvetFocusRing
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
                    elevation = if (focused) 14.dp else 0.dp,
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
                            color = if (focused) ringColor else VelvetFocusRingSoft.copy(alpha = 0.5f),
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

private data class DetailCatalogRowSpec(
    val title: String,
    val categoryKey: String,
)

private val KNOWN_ANIME_STUDIOS = listOf(
    "mappa", "ufotable", "madhouse", "bones", "a-1 pictures", "wit studio",
    "cloverworks", "kyoto animation", "toei animation", "sunrise", "pierrot",
    "production i.g", "trigger", "ghibli", "tms entertainment", "david production",
    "science saru", "studio deen", "j.c.staff", "silver link", "white fox",
    "kinema citrus", "lerche", "passione", "p.a. works", "shaft", "doga kobo",
    "troyca", "eight bit", "project no.9", "studio bind", "bandai namco pictures",
    "bandai namco filmworks", "tatsunoko", "nippon animation", "gainax", "khara",
    "comix wave", "polygon pictures", "lidenfilms", "liden films", "studio kai",
    "sanzigen", "bibury", "satelight", "synergysp", "shin-ei animation",
    "brain's base", "gohands", "zexcs", "seven arcs", "diomedea", "arvo animation",
    "enishiya",
)

private val KNOWN_ANIME_SHORT_STUDIOS = setOf("olm", "nut", "c2c", "8bit", "feel.", "feel", "orange")

private fun isKnownAnimeStudio(studio: String): Boolean {
    val lower = studio.trim().lowercase(Locale.ROOT)
    if (lower.isEmpty()) return false
    if (lower in KNOWN_ANIME_SHORT_STUDIOS) return true
    return KNOWN_ANIME_STUDIOS.any { lower.contains(it) }
}

private fun tmdbGenreId(name: String, isTv: Boolean): Int? {
    return when (name.trim().lowercase(Locale.ROOT)) {
        "animation", "anime" -> 16
        "sci-fi & fantasy" -> if (isTv) 10765 else 878
        "science fiction", "sci-fi" -> if (isTv) 10765 else 878
        "fantasy" -> if (isTv) 10765 else 14
        "action & adventure" -> if (isTv) 10759 else 28
        "action" -> if (isTv) 10759 else 28
        "adventure" -> if (isTv) 10759 else 12
        "drama" -> 18
        "comedy" -> 35
        "thriller" -> 53
        "horror" -> 27
        "crime" -> 80
        "mystery" -> 9648
        "romance" -> 10749
        "documentary" -> 99
        "family" -> 10751
        "war & politics" -> if (isTv) 10768 else 10752
        "war" -> if (isTv) 10768 else 10752
        "history" -> 36
        "music" -> 10402
        "western" -> 37
        "kids" -> 10762
        "soap" -> 10766
        "talk" -> 10767
        "reality" -> 10764
        "news" -> 10763
        "tv movie" -> 10770
        else -> null
    }
}

private fun buildDetailCatalogRowSpecs(detail: MediaDetail): List<DetailCatalogRowSpec> {
    val isTv = detail.mediaType == "tv"
    val mt = if (isTv) "tv" else "movie"
    val cleanGenres = detail.genres.map { it.trim() }.filter { it.isNotEmpty() }
    val hasAnimation = cleanGenres.any {
        it.equals("Animation", ignoreCase = true) || it.contains("Anime", ignoreCase = true)
    }
    val isJapaneseAnime = hasAnimation && (
        detail.originalLanguage?.equals("ja", ignoreCase = true) == true ||
            detail.studios.any { isKnownAnimeStudio(it) }
    )

    val specs = mutableListOf<DetailCatalogRowSpec>()

    // Row 3: Similar Series / Movies (deduped against Collection & More Like This)
    specs += DetailCatalogRowSpec(
        title = if (isTv) "Similar Series" else "Similar Movies",
        categoryKey = "similar:$mt:${detail.id}",
    )

    if (isJapaneseAnime) {
        // Row 4: Primary Anime row (strictly Japanese Animation)
        specs += DetailCatalogRowSpec(
            title = "More Anime",
            categoryKey = "discover:$mt?with_genres=16&with_original_language=ja&sort_by=popularity.desc",
        )
        // Row 5: Secondary Genre Anime row (never pulls live-action Fantasy/Action)
        val secondary = cleanGenres.firstNotNullOfOrNull { g ->
            val gid = tmdbGenreId(g, isTv)
            if (gid != null && gid != 16) g to gid else null
        }
        if (secondary != null) {
            val (g2Name, g2Id) = secondary
            specs += DetailCatalogRowSpec(
                title = "More $g2Name Anime",
                categoryKey = "discover:$mt?with_genres=16,$g2Id&with_original_language=ja&sort_by=popularity.desc",
            )
        }
        // Row 6: Top Rated Anime
        specs += DetailCatalogRowSpec(
            title = "Top Rated Anime",
            categoryKey = "discover:$mt?with_genres=16&with_original_language=ja&sort_by=vote_average.desc&vote_count.gte=200",
        )
    } else {
        val primary = cleanGenres.firstOrNull()?.let { g ->
            tmdbGenreId(g, isTv)?.let { gid -> g to gid }
        }
        if (primary != null) {
            val (g1Name, g1Id) = primary
            // Row 4: Exact Primary Genre row
            specs += DetailCatalogRowSpec(
                title = "More $g1Name",
                categoryKey = "discover:$mt?with_genres=$g1Id&sort_by=popularity.desc",
            )
            // Row 5: Exact Secondary Genre row (when distinct TMDB genre ID exists)
            val secondary = cleanGenres.drop(1).firstNotNullOfOrNull { g ->
                val gid = tmdbGenreId(g, isTv)
                if (gid != null && gid != g1Id) g to gid else null
            }
            if (secondary != null) {
                val (g2Name, g2Id) = secondary
                specs += DetailCatalogRowSpec(
                    title = "More $g2Name",
                    categoryKey = "discover:$mt?with_genres=$g2Id&sort_by=popularity.desc",
                )
            }
            // Row 6: Top Rated Primary Genre
            specs += DetailCatalogRowSpec(
                title = "Top Rated $g1Name",
                categoryKey = "discover:$mt?with_genres=$g1Id&sort_by=vote_average.desc&vote_count.gte=200",
            )
        }
    }

    return specs.distinctBy { it.categoryKey }
}

private fun isHlsUrl(url: String): Boolean =
    url.contains("m3u8", ignoreCase = true) || url.contains("hls_", ignoreCase = true)

private fun formatRuntime(mins: Int): String =
    if (mins >= 60) "${mins / 60}h ${mins % 60}m" else "${mins}m"
