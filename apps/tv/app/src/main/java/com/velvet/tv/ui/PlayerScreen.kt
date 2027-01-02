package com.velvet.tv.ui

import android.graphics.Typeface
import android.media.MediaCodecInfo
import android.media.MediaCodecList
import android.media.audiofx.LoudnessEnhancer
import android.net.Uri
import android.os.Build
import android.text.Layout
import android.util.Log
import android.util.TypedValue
import android.view.KeyEvent
import android.view.LayoutInflater
import androidx.activity.compose.BackHandler
import androidx.annotation.OptIn
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.scaleOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.focusable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsFocusedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.Shadow
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.media3.common.AudioAttributes
import androidx.media3.common.C
import androidx.media3.common.MediaItem as ExoMediaItem
import androidx.media3.common.MimeTypes
import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import androidx.media3.common.TrackSelectionOverride
import androidx.media3.common.Tracks
import androidx.media3.common.VideoSize
import androidx.media3.common.text.Cue
import androidx.media3.common.text.CueGroup
import androidx.media3.common.util.UnstableApi
import androidx.media3.datasource.DefaultHttpDataSource
import androidx.media3.datasource.FileDataSource
import androidx.media3.exoplayer.DefaultLoadControl
import androidx.media3.exoplayer.DefaultRenderersFactory
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.exoplayer.hls.HlsMediaSource
import androidx.media3.exoplayer.mediacodec.MediaCodecInfo as ExoMediaCodecInfo
import androidx.media3.exoplayer.mediacodec.MediaCodecSelector
import androidx.media3.exoplayer.source.DefaultMediaSourceFactory
import androidx.media3.exoplayer.source.MediaSource
import androidx.media3.exoplayer.source.MergingMediaSource
import androidx.media3.exoplayer.source.ProgressiveMediaSource
import androidx.media3.exoplayer.source.SingleSampleMediaSource
import androidx.media3.exoplayer.trackselection.DefaultTrackSelector
import androidx.media3.extractor.DefaultExtractorsFactory
import androidx.media3.ui.CaptionStyleCompat
import androidx.media3.ui.PlayerView
import androidx.media3.ui.SubtitleView
import androidx.tv.material3.ExperimentalTvMaterial3Api
import androidx.tv.material3.Text
import com.velvet.tv.R
import com.velvet.tv.data.VelvetCoreBridge
import com.velvet.tv.model.ActiveStreamInfo
import com.velvet.tv.model.AudioTrackOption
import com.velvet.tv.model.EpisodeItem
import com.velvet.tv.model.ExternalSubtitleItem
import com.velvet.tv.model.MediaItem
import com.velvet.tv.model.StreamSource
import com.velvet.tv.model.SubtitleTrackOption
import com.velvet.tv.model.SubtitleVariant
import com.velvet.tv.model.TvSettings
import com.velvet.tv.theme.FocusCornerRadius
import com.velvet.tv.theme.PillRadius
import com.velvet.tv.theme.VelvetActivePillFill
import com.velvet.tv.theme.VelvetEaseOut
import com.velvet.tv.theme.VelvetFg
import com.velvet.tv.theme.VelvetFocusDurationMs
import com.velvet.tv.theme.VelvetFocusFloatSpring
import com.velvet.tv.theme.VelvetGlassSubtle
import com.velvet.tv.theme.VelvetMuted
import com.velvet.tv.theme.VelvetPureBlack
import com.velvet.tv.theme.VelvetRed
import com.velvet.tv.theme.VelvetSecondaryFill
import com.velvet.tv.ui.components.VelvetArcSpinner
import com.velvet.tv.ui.components.VelvetFrostedPopover
import com.velvet.tv.ui.components.VelvetIcons
import com.velvet.tv.ui.components.velvetBlockFocusWhen
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull
import java.io.File
import java.util.Locale
import kotlin.math.abs

private const val TAG = "VelvetPlayer"
private const val DEFAULT_PLAYER_USER_AGENT =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Chrome/131.0 Safari/537.36"
private const val MAX_PLAYBACK_ATTEMPTS = 10
private const val MAX_P2P_WARMUP_RETRIES = 4
private const val START_STREAM_TIMEOUT_MS = 18_000L
private const val CDN_STUCK_BUFFER_TIMEOUT_MS = 12_000L
private const val STUCK_BUFFER_TIMEOUT_MS = 18_000L
private const val P2P_ACTIVE_EXTRA_WAIT_MS = 12_000L
private const val DEFAULT_OSD_AUTO_HIDE_MS = 4_000L
private const val SEEK_TOAST_DURATION_MS = 950L
private const val SCRUB_PREVIEW_DURATION_MS = 1_400L
private const val STATUS_TOAST_DURATION_MS = 2_200L

private val OsdTextShadow = Shadow(
    color = Color(0xCC000000),
    offset = Offset(0f, 1.5f),
    blurRadius = 6f,
)

private fun isCdnTier(source: StreamSource): Boolean = when (classifySourceTier(source)) {
    SourceTier.NativeCdn, SourceTier.CDN -> true
    SourceTier.Debrid, SourceTier.P2P -> false
}

private data class TrackGroupRef(
    val id: String,
    val group: Tracks.Group,
    val trackIndex: Int,
)

private data class NextEpisodeTarget(
    val season: Int,
    val episode: Int,
    val episodeName: String,
) {
    val label: String
        get() = String.format(Locale.US, "S%02dE%02d", season, episode)

    val subtitle: String
        get() = if (episodeName.isNotBlank()) "$label · $episodeName" else label
}

@OptIn(UnstableApi::class)
@kotlin.OptIn(ExperimentalTvMaterial3Api::class)
@Composable
fun PlayerScreen(
    bridge: VelvetCoreBridge,
    title: String,
    source: StreamSource,
    initialStreamInfo: ActiveStreamInfo,
    onExit: () -> Unit,
    episodeSubtitle: String? = null,
    initialPositionMs: Long = 0L,
    availableSources: List<StreamSource> = emptyList(),
    onOpenSourceChooser: (() -> Unit)? = null,
    onProgressUpdate: ((posMs: Long, durMs: Long) -> Unit)? = null,
    seekStepSecs: Int = 10,
    defaultQuality: String = "auto",
    preferCdnFirst: Boolean = true,
    allowTunneling: Boolean = false,
    onSourceSwitched: ((StreamSource, ActiveStreamInfo) -> Unit)? = null,
    settings: TvSettings? = null,
    onUpdateSettings: ((TvSettings) -> Unit)? = null,
    mediaItem: MediaItem? = null,
    season: Int? = null,
    episode: Int? = null,
    onSwitchEpisode: (
        (
            nextSeason: Int,
            nextEpisode: Int,
            nextSubtitle: String,
            nextSource: StreamSource,
            nextInfo: ActiveStreamInfo,
        ) -> Unit
    )? = null,
    pendingResolve: Boolean = false,
    imdbId: String? = null,
    initialManualLocked: Boolean = false,
) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val strings = LocalTvStrings.current

    val effectiveSeekStepMs = ((settings?.seekStepSecs ?: seekStepSecs).coerceIn(5, 60)) * 1_000L
    val effectiveOsdHideMs = (settings?.osdHideDelayMs?.toLong() ?: DEFAULT_OSD_AUTO_HIDE_MS)
        .coerceIn(2_000L, 10_000L)
    val effectivePreferCdnFirst = settings?.useCdnFirst ?: preferCdnFirst
    val effectiveAllowTunneling = settings?.useTunneling ?: allowTunneling
    val effectiveHwDecode = settings?.hwDecode ?: true
    val effectiveAutoCapQuality = settings?.autoCapQualityToScreen ?: true
    val effectiveAudioPassthrough = settings?.audioPassthrough ?: false
    val effectiveAudioNightMode = settings?.audioNightMode ?: false
    val effectivePerfHud = settings?.perfHud ?: false
    val effectiveAutoPlayNext = settings?.autoPlayNext ?: true
    val effectiveNextEpCountdownSecs = (settings?.nextEpCountdownSecs ?: 10).coerceIn(0, 60)
    val effectivePreferredAudioLang = settings?.audioLang?.lowercase(Locale.US)?.ifBlank { "original" } ?: "original"
    val effectivePreferredSubLang = settings?.subtitleLang?.lowercase(Locale.US)?.ifBlank { "en" } ?: "en"

    val screenMaxSize = remember(context) {
        val dm = context.resources.displayMetrics
        val w = maxOf(dm.widthPixels, dm.heightPixels).coerceAtLeast(1280)
        val h = minOf(dm.widthPixels, dm.heightPixels).coerceAtLeast(720)
        w to h
    }

    var dynamicAvailableSources by remember(availableSources) { mutableStateOf(availableSources) }
    var isPendingResolving by remember(source, initialStreamInfo.streamUrl, pendingResolve) {
        mutableStateOf(
            pendingResolve &&
                initialStreamInfo.streamUrl.isBlank() &&
                source.directUrl.isNullOrBlank(),
        )
    }
    var pendingStatusText by remember { mutableStateOf("Finding best streams…") }
    var resolvedImdbId by remember(mediaItem?.id, imdbId) { mutableStateOf(imdbId.orEmpty()) }

    // Candidate queue: requested source first, then ranked backups across CDN / Native CDN / P2P
    val candidateQueue = remember(source, dynamicAvailableSources, effectivePreferCdnFirst) {
        val rankedBackups = rankSourcesForPlayback(dynamicAvailableSources, preferCdnFirst = effectivePreferCdnFirst)
        val base = if (source.directUrl.isNullOrBlank() && source.infoHash.isBlank()) {
            rankedBackups
        } else {
            listOf(source) + rankedBackups
        }
        base.distinctBy { candidate ->
            listOf(candidate.id, candidate.directUrl.orEmpty(), candidate.infoHash).joinToString("|")
        }
    }

    var attemptIndex by remember(source, initialStreamInfo.streamUrl) { mutableIntStateOf(0) }
    var consecutiveCdnFailures by remember(mediaItem?.id, season, episode) { mutableIntStateOf(0) }
    var failedSourceIds by remember(mediaItem?.id, season, episode) { mutableStateOf(emptySet<String>()) }
    var activeSource by remember(source, initialStreamInfo.streamUrl) { mutableStateOf(source) }
    var activeStreamInfo by remember(source, initialStreamInfo.streamUrl) {
        val resolvedUrl = if (isDirectHttpSource(source)) {
            source.directUrl.orEmpty()
        } else {
            initialStreamInfo.streamUrl.ifBlank { source.directUrl.orEmpty() }
        }
        mutableStateOf(initialStreamInfo.copy(streamUrl = resolvedUrl))
    }
    var activeEpisodeSubtitle by remember(episodeSubtitle) { mutableStateOf(episodeSubtitle) }
    var activeSeason by remember(season) { mutableStateOf(season) }
    var activeEpisode by remember(episode) { mutableStateOf(episode) }
    var nextEpisodeTarget by remember(mediaItem?.id, activeSeason, activeEpisode) {
        mutableStateOf<NextEpisodeTarget?>(null)
    }
    var isLoadingNextEpisode by remember { mutableStateOf(false) }
    var nextEpDismissed by remember(mediaItem?.id, activeSeason, activeEpisode) { mutableStateOf(false) }
    var nextEpCountdownRemaining by remember(mediaItem?.id, activeSeason, activeEpisode) { mutableIntStateOf(-1) }
    var nextEpEndedTriggered by remember(mediaItem?.id, activeSeason, activeEpisode) { mutableStateOf(false) }

    var isSwitchingSource by remember { mutableStateOf(false) }
    var isExiting by remember { mutableStateOf(false) }
    var exitProgressReported by remember { mutableStateOf(false) }
    var manualSourceLocked by remember(mediaItem?.id, activeSeason, activeEpisode, initialManualLocked) {
        mutableStateOf(initialManualLocked)
    }
    var awaitingSourceChooserPick by remember { mutableStateOf(false) }
    var lastPlayerSourceId by remember(mediaItem?.id, activeSeason, activeEpisode) {
        mutableStateOf(source.id)
    }
    var statusToastText by remember { mutableStateOf<String?>(null) }
    var statusToastTick by remember { mutableLongStateOf(0L) }
    var forceHlsFallback by remember { mutableStateOf(false) }
    var p2pRetryCount by remember { mutableIntStateOf(0) }
    val p2pRetryAtomic = remember { java.util.concurrent.atomic.AtomicInteger(0) }
    LaunchedEffect(activeSource.id) {
        p2pRetryAtomic.set(0)
        p2pRetryCount = 0
    }
    var reloadNonce by remember { mutableIntStateOf(0) }
    var ownedFailoverHashes by remember { mutableStateOf(emptySet<String>()) }
    var preparedStreamKey by remember { mutableStateOf<String?>(null) }
    var preparedBaseStreamKey by remember { mutableStateOf<String?>(null) }
    var prepareStartedAtMs by remember { mutableLongStateOf(0L) }

    var isPlaying by remember { mutableStateOf(true) }
    var isBuffering by remember { mutableStateOf(true) }
    var playbackError by remember { mutableStateOf<String?>(null) }
    var positionMs by remember { mutableLongStateOf(initialPositionMs.coerceAtLeast(0L)) }
    var bufferedMs by remember { mutableLongStateOf(0L) }
    var durationMs by remember { mutableLongStateOf(0L) }
    var playbackSpeed by remember { mutableFloatStateOf(1.0f) }
    var hasRenderedFirstFrame by remember { mutableStateOf(false) }
    var videoWidth by remember { mutableIntStateOf(0) }
    var videoHeight by remember { mutableIntStateOf(0) }
    var detectedVideoCodec by remember { mutableStateOf<String?>(null) }
    var detectedAudioCodec by remember { mutableStateOf<String?>(null) }
    var detectedFrameRate by remember { mutableFloatStateOf(0f) }

    var showOverlay by remember { mutableStateOf(true) }
    var isScrubbing by remember { mutableStateOf(false) }
    var scrubFocused by remember { mutableStateOf(false) }
    var scrubPreviewMs by remember { mutableLongStateOf(0L) }
    var activePopover by remember { mutableStateOf(PlayerPopover.None) }
    var pendingRestorePopover by remember { mutableStateOf<PlayerPopover?>(null) }
    var selectedQualityKey by remember {
        mutableStateOf((settings?.defaultQuality ?: defaultQuality).lowercase().ifBlank { "auto" })
    }
    var lastInteractionTick by remember { mutableLongStateOf(0L) }
    var lastScrubTick by remember { mutableLongStateOf(0L) }
    var liveStats by remember(activeStreamInfo.infoHash) { mutableStateOf(activeStreamInfo) }
    var rootHasFocus by remember { mutableStateOf(true) }

    // Center instant seek feedback toast when scrubbing while OSD is hidden
    var seekToastDeltaSec by remember { mutableIntStateOf(0) }
    var seekToastTargetMs by remember { mutableLongStateOf(0L) }
    var seekToastTick by remember { mutableLongStateOf(0L) }

    // Audio / subtitle tracks & live appearance settings
    var audioTrackOptions by remember { mutableStateOf<List<AudioTrackOption>>(emptyList()) }
    var subtitleTrackOptions by remember { mutableStateOf<List<SubtitleTrackOption>>(emptyList()) }
    var audioTrackRefs by remember { mutableStateOf<Map<String, TrackGroupRef>>(emptyMap()) }
    var subtitleTrackRefs by remember { mutableStateOf<Map<String, TrackGroupRef>>(emptyMap()) }
    var selectedVariantId by remember { mutableStateOf("default") }
    var subtitleOffsetSec by remember(settings?.subtitleOffsetMs) {
        mutableFloatStateOf((settings?.subtitleOffsetMs ?: 0) / 1000f)
    }
    var audioOffsetSec by remember { mutableFloatStateOf(0f) }
    var subtitleFontSize by remember(settings?.subtitleFontSize) {
        mutableIntStateOf((settings?.subtitleFontSize ?: 22).coerceIn(18, 36))
    }
    var subtitleColorHex by remember(settings?.subColor) {
        mutableStateOf(settings?.subColor ?: "#FFFFFF")
    }
    var subtitleEdgeStyle by remember(settings?.subEdgeStyle) {
        mutableStateOf(settings?.subEdgeStyle ?: "drop_shadow")
    }
    var subtitleBgOpacity by remember(settings?.subBgOpacity) {
        mutableIntStateOf((settings?.subBgOpacity ?: 0).coerceIn(0, 100))
    }
    val subtitleFontStyle = settings?.subFontStyle ?: "sans"
    val subtitleAlignment = settings?.subAlignment ?: "center"
    val subtitleOutlineSize = (settings?.subOutlineSize ?: 2).coerceIn(0, 5)
    val subtitleVerticalMargin = settings?.subVerticalMargin ?: 36
    val effectiveSubtitleOffsetMs = (subtitleOffsetSec * 1000f).toInt().coerceIn(-5_000, 5_000)

    var subtitleViewRef by remember { mutableStateOf<SubtitleView?>(null) }
    var currentRawCues by remember { mutableStateOf<List<Cue>>(emptyList()) }
    var cueGeneration by remember { mutableLongStateOf(0L) }
    var manualAudioSelected by remember { mutableStateOf(false) }
    var manualSubSelected by remember { mutableStateOf(false) }
    var externalSubtitles by remember(mediaItem?.id, activeSeason, activeEpisode) {
        mutableStateOf<List<ExternalSubtitleItem>>(emptyList())
    }
    var activeExternalSubId by remember { mutableStateOf<String?>(null) }
    var attachedSubtitlePath by remember { mutableStateOf<String?>(null) }
    var attachedSubtitleMime by remember { mutableStateOf<String?>(null) }
    var attachedSubtitleLang by remember { mutableStateOf<String?>(null) }
    var attachedSubtitleLabel by remember { mutableStateOf<String?>(null) }
    var hasEmbeddedTracksSnapshot by remember { mutableStateOf(false) }
    var embeddedTrackLangs by remember { mutableStateOf<Set<String>>(emptySet()) }
    var autoExternalAttempted by remember { mutableStateOf(false) }
    var audioSessionId by remember { mutableIntStateOf(C.AUDIO_SESSION_ID_UNSET) }

    // Safe emulator tunneling guard preserved; respects settings.useTunneling on hardware TVs
    val tunnelingSupported = remember(effectiveAllowTunneling) {
        effectiveAllowTunneling && deviceSupportsSafeTunneling()
    }
    var useTunneling by remember(tunnelingSupported) { mutableStateOf(tunnelingSupported) }
    var attemptedTunnelFallback by remember { mutableStateOf(false) }

    // Keep state identities stable across exoPlayer's lifetime (avoid stale MutableState captures
    // in DisposableEffect listener) and reset per-stream flags here BEFORE prepare() runs.
    LaunchedEffect(activeSource.id, activeStreamInfo.streamUrl) {
        manualAudioSelected = false
        manualSubSelected = false
        activeExternalSubId = null
        attachedSubtitlePath = null
        attachedSubtitleMime = null
        attachedSubtitleLang = null
        attachedSubtitleLabel = null
        hasEmbeddedTracksSnapshot = false
        embeddedTrackLangs = emptySet()
        autoExternalAttempted = false
        attemptedTunnelFallback = false
    }

    val rootFocusRequester = remember { FocusRequester() }
    val scrubBarRequester = remember { FocusRequester() }
    val playPauseRequester = remember { FocusRequester() }
    val audioSubsRequester = remember { FocusRequester() }
    val qualityRequester = remember { FocusRequester() }
    val tierToggleRequester = remember { FocusRequester() }
    val speedRequester = remember { FocusRequester() }
    val statsRequester = remember { FocusRequester() }
    val upNextPlayRequester = remember { FocusRequester() }

    val trackSelector = remember {
        DefaultTrackSelector(context).apply {
            setParameters(
                applyTrackPreferencesToBuilder(
                    builder = applyQualityToBuilder(
                        builder = buildUponParameters().setTunnelingEnabled(useTunneling),
                        qualityKey = selectedQualityKey,
                        autoCapToScreen = effectiveAutoCapQuality,
                        screenMaxWidth = screenMaxSize.first,
                        screenMaxHeight = screenMaxSize.second,
                    ),
                    preferredAudioLang = effectivePreferredAudioLang,
                    preferredSubLang = effectivePreferredSubLang,
                    audioPassthrough = effectiveAudioPassthrough,
                    applyAudioLang = true,
                    applySubLang = true,
                ),
            )
        }
    }

    val initialIsLocalP2p = remember(source, initialStreamInfo.streamUrl) {
        val url = initialStreamInfo.streamUrl.ifBlank { source.directUrl.orEmpty() }
        isLoopbackStreamUrl(url) || classifySourceTier(source) == SourceTier.P2P
    }

    val exoPlayer = remember {
        val preferSoftwareVideo = isEmulatorDevice() || !effectiveHwDecode
        val renderersFactory = DefaultRenderersFactory(context)
            .setExtensionRendererMode(
                if (effectiveHwDecode && !isEmulatorDevice()) {
                    DefaultRenderersFactory.EXTENSION_RENDERER_MODE_ON
                } else {
                    DefaultRenderersFactory.EXTENSION_RENDERER_MODE_PREFER
                },
            )
            .setMediaCodecSelector(buildMediaCodecSelector(preferSoftwareVideo))
            .setEnableDecoderFallback(true)
            .setEnableAudioFloatOutput(false)

        // Tuned LoadControl for near-instant first-frame on CDN & smooth P2P buffering
        val loadControl = DefaultLoadControl.Builder()
            .setBufferDurationsMs(
                /* minBufferMs = */ 15_000,
                /* maxBufferMs = */ 50_000,
                /* bufferForPlaybackMs = */ if (initialIsLocalP2p) 1_500 else 600,
                /* bufferForPlaybackAfterRebufferMs = */ if (initialIsLocalP2p) 3_000 else 1_500,
            )
            .setBackBuffer(/* backBufferDurationMs = */ 15_000, /* retainBackBufferFromKeyframe = */ true)
            .setPrioritizeTimeOverSizeThresholds(true)
            .build()

        val audioAttributes = AudioAttributes.Builder()
            .setUsage(C.USAGE_MEDIA)
            .setContentType(C.AUDIO_CONTENT_TYPE_MOVIE)
            .build()

        ExoPlayer.Builder(context, renderersFactory)
            .setTrackSelector(trackSelector)
            .setLoadControl(loadControl)
            .setAudioAttributes(audioAttributes, true)
            .build()
    }

    // Apply live track preferences (quality cap, audio/sub language, passthrough) when settings change
    LaunchedEffect(
        selectedQualityKey,
        effectiveAutoCapQuality,
        effectivePreferredAudioLang,
        effectivePreferredSubLang,
        effectiveAudioPassthrough,
        useTunneling,
        manualAudioSelected,
        manualSubSelected,
    ) {
        val builder = trackSelector.buildUponParameters().setTunnelingEnabled(useTunneling)
        applyQualityToBuilder(
            builder = builder,
            qualityKey = selectedQualityKey,
            autoCapToScreen = effectiveAutoCapQuality,
            screenMaxWidth = screenMaxSize.first,
            screenMaxHeight = screenMaxSize.second,
        )
        applyTrackPreferencesToBuilder(
            builder = builder,
            preferredAudioLang = effectivePreferredAudioLang,
            preferredSubLang = effectivePreferredSubLang,
            audioPassthrough = effectiveAudioPassthrough,
            applyAudioLang = !manualAudioSelected,
            applySubLang = !manualSubSelected,
        )
        trackSelector.setParameters(builder)
    }

    // Apply live Night Mode loudness leveling on active ExoPlayer audio session
    DisposableEffect(exoPlayer, audioSessionId, effectiveAudioNightMode) {
        val resolvedSessionId = if (audioSessionId > 0) audioSessionId else exoPlayer.audioSessionId
        var enhancer: LoudnessEnhancer? = null
        if (effectiveAudioNightMode && resolvedSessionId != C.AUDIO_SESSION_ID_UNSET && resolvedSessionId > 0) {
            enhancer = runCatching {
                LoudnessEnhancer(resolvedSessionId).apply {
                    setTargetGain(450)
                    enabled = true
                }
            }.getOrNull()
        }
        onDispose {
            runCatching { enhancer?.release() }
        }
    }

    // Re-apply subtitle styling & alignment immediately whenever any subtitle setting changes
    LaunchedEffect(
        subtitleViewRef,
        subtitleFontSize,
        subtitleColorHex,
        subtitleFontStyle,
        subtitleEdgeStyle,
        subtitleBgOpacity,
        subtitleOutlineSize,
        subtitleVerticalMargin,
        subtitleAlignment,
    ) {
        val subView = subtitleViewRef ?: return@LaunchedEffect
        applySubtitleStylingToView(
            subView = subView,
            fontSizeSp = subtitleFontSize,
            colorHex = subtitleColorHex,
            fontStyle = subtitleFontStyle,
            edgeStyle = subtitleEdgeStyle,
            bgOpacityPct = subtitleBgOpacity,
            outlineSize = subtitleOutlineSize,
            verticalMarginPx = subtitleVerticalMargin,
        )
        if (currentRawCues.isNotEmpty() || subtitleAlignment != "center") {
            val aligned = transformCuesForAlignment(currentRawCues, subtitleAlignment)
            subView.post { if (!isExiting) subView.setCues(aligned) }
        }
    }

    // Instant pending-resolve mode: resolve & start stream inside Player with spinner
    LaunchedEffect(isPendingResolving, mediaItem?.id, activeSeason, activeEpisode) {
        if (!isPendingResolving || isExiting) return@LaunchedEffect
        val item = mediaItem
        if (item == null) {
            isPendingResolving = false
            isBuffering = false
            playbackError = "Missing media info"
            return@LaunchedEffect
        }
        isBuffering = true
        playbackError = null
        pendingStatusText = "Finding best streams…"
        try {
            val imdb = resolvedImdbId.ifBlank {
                runCatching { bridge.getMediaDetail(item.mediaType, item.id).imdbId.orEmpty() }
                    .onFailure { if (it is CancellationException) throw it }
                    .getOrDefault("")
            }
            if (imdb.isNotBlank()) resolvedImdbId = imdb
            if (imdb.isBlank()) {
                isBuffering = false
                playbackError = "Missing IMDb ID for stream lookup"
                return@LaunchedEffect
            }
            val lookupTitle = cleanLookupTitle(item.title)
            val streams = runCatching {
                bridge.resolveStreams(
                    mediaType = item.mediaType,
                    imdbId = imdb,
                    season = activeSeason,
                    episode = activeEpisode,
                    title = lookupTitle,
                    year = item.year.orEmpty(),
                    tmdbId = item.id,
                )
            }.onFailure { if (it is CancellationException) throw it }
                .getOrDefault(emptyList())
            if (isExiting) return@LaunchedEffect

            val ranked = rankSourcesForPlayback(streams, preferCdnFirst = effectivePreferCdnFirst)
            if (ranked.isEmpty()) {
                isBuffering = false
                playbackError = "No streams found for this title"
                return@LaunchedEffect
            }
            dynamicAvailableSources = ranked

            val failed = mutableSetOf<String>()
            var cdnFails = 0
            var tried = 0
            val maxTry = minOf(MAX_PLAYBACK_ATTEMPTS, ranked.size)
            var startedPair: Pair<StreamSource, ActiveStreamInfo>? = null

            while (tried < maxTry && !isExiting) {
                val escalate = cdnFails >= 2
                val candidateIdx = if (escalate) {
                    ranked.indexOfFirst { classifySourceTier(it) == SourceTier.P2P && it.id !in failed }
                        .takeIf { it >= 0 }
                        ?: ranked.indexOfFirst { it.id !in failed }
                } else {
                    ranked.indexOfFirst { it.id !in failed }
                }
                if (candidateIdx < 0) break
                val candidate = ranked[candidateIdx]
                val tierLabel = classifySourceTier(candidate).label
                if (escalate && tierLabel == "P2P") {
                    statusToastText = "CDN unavailable · Switching to P2P"
                    statusToastTick += 1L
                }
                pendingStatusText = "Starting ${candidate.quality.ifBlank { "stream" }} · $tierLabel…"
                tried += 1

                val info = if (isDirectHttpSource(candidate)) {
                    candidate.directUrl?.takeIf { it.isNotBlank() }?.let { directUrl ->
                        ActiveStreamInfo(
                            infoHash = candidate.infoHash.ifBlank { candidate.id },
                            fileIdx = candidate.fileIdx ?: 0,
                            fileName = candidate.filename ?: candidate.title,
                            fileSize = candidate.sizeBytes ?: 0L,
                            streamUrl = directUrl,
                            downloadedBytes = 0L,
                            downloadSpeedMbps = 0.0,
                            peersLive = 0,
                            progressPct = 0.0,
                            state = "direct",
                        )
                    }
                } else {
                    withTimeoutOrNull(START_STREAM_TIMEOUT_MS) {
                        runCatching { bridge.startStream(candidate) }
                            .onFailure { err ->
                                if (err is CancellationException) throw err
                                Log.w(TAG, "Pending resolve startStream failed for ${candidate.id}: ${err.message}")
                            }
                            .getOrNull()
                    }
                }
                if (isExiting) {
                    info?.infoHash?.takeIf { it.isNotBlank() && it != initialStreamInfo.infoHash }?.let { hash ->
                        CoroutineScope(Dispatchers.IO + SupervisorJob()).launch {
                            runCatching { bridge.stopStream(hash) }
                        }
                    }
                    return@LaunchedEffect
                }
                if (info != null && info.streamUrl.isNotBlank()) {
                    startedPair = candidate to info
                    attemptIndex = candidateIdx
                    break
                }
                failed += candidate.id
                if (isCdnTier(candidate)) cdnFails += 1
            }

            failedSourceIds = failed
            consecutiveCdnFailures = cdnFails

            if (startedPair != null) {
                val (chosen, info) = startedPair
                if (info.infoHash.isNotBlank() && info.infoHash != initialStreamInfo.infoHash) {
                    ownedFailoverHashes = ownedFailoverHashes + info.infoHash
                }
                lastPlayerSourceId = chosen.id
                activeSource = chosen
                activeStreamInfo = info
                liveStats = info
                onSourceSwitched?.invoke(chosen, info)
            } else if (!isExiting) {
                isBuffering = false
                playbackError = "Could not start any stream"
            }
        } finally {
            isPendingResolving = false
        }
    }

    // Fetch multi-source synced external subtitles (OpenSubtitles + Gestdown + Wyzie) in background
    LaunchedEffect(
        mediaItem?.id,
        activeSeason,
        activeEpisode,
        activeSource.id,
        activeStreamInfo.fileName,
        resolvedImdbId,
        isPendingResolving,
    ) {
        if (isExiting || isPendingResolving) return@LaunchedEffect
        val item = mediaItem ?: return@LaunchedEffect
        val imdb = resolvedImdbId.ifBlank {
            runCatching { bridge.getMediaDetail(item.mediaType, item.id).imdbId.orEmpty() }
                .onFailure { if (it is CancellationException) throw it }
                .getOrDefault("")
        }
        if (imdb.isNotBlank() && resolvedImdbId.isBlank()) {
            resolvedImdbId = imdb
        }
        val releaseHint = activeSource.filename?.takeIf { it.isNotBlank() }
            ?: activeStreamInfo.fileName.takeIf { it.isNotBlank() }
        val lookupTitle = cleanLookupTitle(item.title)
        val fetched = runCatching {
            bridge.fetchExternalSubtitles(
                mediaType = item.mediaType,
                imdbId = imdb,
                tmdbId = item.id,
                title = lookupTitle,
                season = activeSeason,
                episode = activeEpisode,
                releaseHint = releaseHint,
            )
        }.onFailure { err ->
            if (err is CancellationException) throw err
            Log.w(TAG, "fetchExternalSubtitles failed: ${err.message}")
        }.getOrDefault(emptyList())
        if (isExiting) return@LaunchedEffect
        Log.i(
            TAG,
            "Subtitle providers fetched count=${fetched.size} langs=${fetched.map { it.langCode }.distinct().take(10)}",
        )
        externalSubtitles = fetched
    }

    // Auto-download and attach top-ranked synced external subtitle when needed
    LaunchedEffect(
        externalSubtitles,
        hasEmbeddedTracksSnapshot,
        embeddedTrackLangs,
        effectivePreferredSubLang,
        settings?.subtitleSourcePriority,
        manualSubSelected,
        isPendingResolving,
        isExiting,
    ) {
        if (isExiting || isPendingResolving || manualSubSelected || autoExternalAttempted) return@LaunchedEffect
        if (effectivePreferredSubLang.isBlank() || effectivePreferredSubLang == "off") return@LaunchedEffect
        if (externalSubtitles.isEmpty()) return@LaunchedEffect

        val priority = settings?.subtitleSourcePriority?.lowercase(Locale.US) ?: "embedded_first"
        val preferExternal = priority == "opensubtitles_first" || priority == "external_first"
        if (!preferExternal && !hasEmbeddedTracksSnapshot) return@LaunchedEffect
        val hasMatchingEmbedded = embeddedTrackLangs.any { subLangMatches(it, effectivePreferredSubLang) }
        if (!preferExternal && hasMatchingEmbedded) return@LaunchedEffect

        val candidates = externalSubtitles
            .filter { subLangMatches(it.langCode, effectivePreferredSubLang) }
            .sortedWith(
                compareByDescending<ExternalSubtitleItem> { if (it.isSynced) 1 else 0 }
                    .thenByDescending { it.score },
            )
            .take(3)
        if (candidates.isEmpty()) return@LaunchedEffect

        // Never mark autoExternalAttempted before download finishes: onTracksChanged cancels this
        // LaunchedEffect mid-suspend, and re-entry would otherwise bail out permanently.
        var attached = false
        for (best in candidates) {
            val cacheKey = buildSubCacheKey(best)
            val localPath = runCatching { bridge.downloadSubtitleToCache(best.url, cacheKey) }
                .onFailure { if (it is CancellationException) throw it }
                .getOrNull()
            if (isExiting || manualSubSelected) return@LaunchedEffect
            if (localPath.isNullOrBlank() || !File(localPath).isFile) {
                Log.w(TAG, "Auto-attach subtitle download failed id=${best.id} lang=${best.langCode} provider=${best.provider}")
                continue
            }

            Log.i(
                TAG,
                "Auto-attaching external subtitle id=${best.id} lang=${best.langCode} " +
                    "provider=${best.provider} synced=${best.isSynced} path=$localPath",
            )
            attachedSubtitleMime = subtitleMimeType(best.format, localPath)
            attachedSubtitleLang = normalizeSubLang(best.langCode)
            attachedSubtitleLabel = best.displayName.ifBlank { best.langName }
            activeExternalSubId = best.id
            attachedSubtitlePath = localPath
            trackSelector.setParameters(
                trackSelector.buildUponParameters()
                    .setTrackTypeDisabled(C.TRACK_TYPE_TEXT, false)
                    .clearOverridesOfType(C.TRACK_TYPE_TEXT),
            )
            attached = true
            break
        }
        if (attached || candidates.isNotEmpty()) {
            autoExternalAttempted = true
        }
    }

    // Discover whether this series episode has a next episode
    LaunchedEffect(mediaItem?.id, mediaItem?.mediaType, activeSeason, activeEpisode) {
        nextEpisodeTarget = null
        val item = mediaItem ?: return@LaunchedEffect
        val curSeason = activeSeason ?: return@LaunchedEffect
        val curEp = activeEpisode ?: return@LaunchedEffect
        if (!item.mediaType.equals("tv", ignoreCase = true) || curSeason <= 0 || curEp <= 0) {
            return@LaunchedEffect
        }
        val episodes: List<EpisodeItem> = runCatching {
            bridge.getSeasonEpisodes(item.id, curSeason)
        }.getOrDefault(emptyList())
        val sameSeasonNext = episodes.firstOrNull { it.episodeNumber == curEp + 1 }
        if (sameSeasonNext != null) {
            nextEpisodeTarget = NextEpisodeTarget(
                season = curSeason,
                episode = sameSeasonNext.episodeNumber,
                episodeName = sameSeasonNext.name,
            )
            return@LaunchedEffect
        }
        // Check first episode of next season
        val nextSeasonEps = runCatching {
            bridge.getSeasonEpisodes(item.id, curSeason + 1)
        }.getOrDefault(emptyList())
        val nextSeasonFirst = nextSeasonEps.firstOrNull { it.episodeNumber >= 1 }
        if (nextSeasonFirst != null) {
            nextEpisodeTarget = NextEpisodeTarget(
                season = curSeason + 1,
                episode = nextSeasonFirst.episodeNumber,
                episodeName = nextSeasonFirst.name,
            )
        }
    }

    // Detect manual source pick returning from SourceChooser and lock it
    LaunchedEffect(source.id) {
        if (source.id != lastPlayerSourceId) {
            if (awaitingSourceChooserPick) {
                manualSourceLocked = true
                awaitingSourceChooserPick = false
                Log.i(TAG, "Manual source locked via SourceChooser: id=${source.id}")
            }
            lastPlayerSourceId = source.id
        }
    }

    fun showStatusToast(message: String) {
        statusToastText = message
        statusToastTick += 1L
    }

    fun persistSettings(transform: (TvSettings) -> TvSettings) {
        val current = settings ?: return
        val updater = onUpdateSettings ?: return
        updater(transform(current))
    }

    fun handleExit() {
        if (isExiting) return
        isExiting = true
        isBuffering = false
        isSwitchingSource = false
        isLoadingNextEpisode = false
        activePopover = PlayerPopover.None
        if (!exitProgressReported) {
            exitProgressReported = true
            runCatching {
                val finalPos = exoPlayer.currentPosition.coerceAtLeast(0L)
                val finalDur = exoPlayer.duration.coerceAtLeast(durationMs)
                if (finalDur > 0L) onProgressUpdate?.invoke(finalPos, finalDur)
            }
        }
        runCatching {
            exoPlayer.playWhenReady = false
            exoPlayer.stop()
        }
        onExit()
    }

    suspend fun startStreamWithTimeout(targetSource: StreamSource): ActiveStreamInfo? {
        return if (isDirectHttpSource(targetSource)) {
            targetSource.directUrl?.takeIf { it.isNotBlank() }?.let { directUrl ->
                ActiveStreamInfo(
                    infoHash = targetSource.infoHash.ifBlank { targetSource.id },
                    fileIdx = targetSource.fileIdx ?: 0,
                    fileName = targetSource.filename ?: targetSource.title,
                    fileSize = targetSource.sizeBytes ?: 0L,
                    streamUrl = directUrl,
                    downloadedBytes = 0L,
                    downloadSpeedMbps = 0.0,
                    peersLive = 0,
                    progressPct = 0.0,
                    state = "direct",
                )
            }
        } else {
            withTimeoutOrNull(START_STREAM_TIMEOUT_MS) {
                runCatching { bridge.startStream(targetSource) }
                    .onFailure { err ->
                        if (err is CancellationException) throw err
                        Log.w(TAG, "bridge.startStream failed for ${targetSource.id}: ${err.message}", err)
                    }
                    .getOrNull()
            }.also { result ->
                if (result == null) {
                    Log.w(TAG, "bridge.startStream timed out/failed for ${targetSource.id}")
                }
            }
        }
    }

    fun tryFailover(reason: String, isFatalUnplayableError: Boolean = false) {
        if (isExiting || isPendingResolving) return
        if (manualSourceLocked && !isFatalUnplayableError) {
            Log.i(
                TAG,
                "Manual source locked: skipping non-fatal auto-failover for source=${activeSource.id} reason=\"$reason\"",
            )
            return
        }
        if (isSwitchingSource) {
            Log.d(TAG, "Failover already in progress; ignoring duplicate reason=\"$reason\"")
            return
        }
        val queueSnapshot = candidateQueue
        val maxAttempts = minOf(MAX_PLAYBACK_ATTEMPTS, queueSnapshot.size)
        if (queueSnapshot.isEmpty()) {
            isBuffering = false
            playbackError = reason
            return
        }

        val failedCurrent = activeSource
        val updatedFailedIds = failedSourceIds + failedCurrent.id
        failedSourceIds = updatedFailedIds
        var cdnFailCount = if (isCdnTier(failedCurrent)) consecutiveCdnFailures + 1 else consecutiveCdnFailures
        consecutiveCdnFailures = cdnFailCount

        isSwitchingSource = true
        isBuffering = true
        playbackError = null
        forceHlsFallback = false
        p2pRetryAtomic.set(0)
        p2pRetryCount = 0
        hasRenderedFirstFrame = false

        scope.launch {
            try {
                var localFailed = updatedFailedIds
                var cursorIdx = attemptIndex
                var attemptsTried = 0
                while (localFailed.size <= maxAttempts && !isExiting) {
                    val escalateToP2p = cdnFailCount >= 2
                    val nextIdx = if (escalateToP2p) {
                        queueSnapshot.indexOfFirst { c ->
                            classifySourceTier(c) == SourceTier.P2P && c.id !in localFailed
                        }.takeIf { it >= 0 }
                            ?: queueSnapshot.indexOfFirst { c -> c.id !in localFailed }
                    } else {
                        (cursorIdx + 1 until queueSnapshot.size).firstOrNull { i ->
                            queueSnapshot[i].id !in localFailed
                        } ?: queueSnapshot.indexOfFirst { c -> c.id !in localFailed }
                    }
                    if (nextIdx < 0 || nextIdx >= queueSnapshot.size) break

                    val nextSource = queueSnapshot[nextIdx]
                    val nextTier = classifySourceTier(nextSource)
                    if (escalateToP2p && nextTier == SourceTier.P2P) {
                        Log.w(
                            TAG,
                            "Escalating CDN->P2P after $cdnFailCount consecutive CDN failures: " +
                                "nextId=${nextSource.id} quality=${nextSource.quality}",
                        )
                        showStatusToast("CDN unavailable · Switching to P2P")
                    } else if (manualSourceLocked && isFatalUnplayableError) {
                        Log.w(
                            TAG,
                            "Fatal unplayable error on manually locked source=${failedCurrent.id} after retries; " +
                                "recovering via failover to nextId=${nextSource.id} tier=${nextTier.label}: $reason",
                        )
                        showStatusToast("Stream failed · Switching to ${nextTier.label}")
                    } else {
                        Log.w(
                            TAG,
                            "Auto-failover [$cursorIdx->$nextIdx] reason=\"$reason\" nextId=${nextSource.id} " +
                                "tier=${nextTier.label} quality=${nextSource.quality}",
                        )
                    }

                    cursorIdx = nextIdx
                    attemptIndex = nextIdx
                    attemptsTried += 1

                    val resolvedInfo = startStreamWithTimeout(nextSource)
                    if (isExiting) {
                        resolvedInfo?.infoHash?.takeIf { it.isNotBlank() && it != initialStreamInfo.infoHash }?.let { hash ->
                            CoroutineScope(Dispatchers.IO + SupervisorJob()).launch {
                                runCatching { bridge.stopStream(hash) }
                            }
                        }
                        return@launch
                    }

                    if (resolvedInfo != null && resolvedInfo.streamUrl.isNotBlank()) {
                        val prevHash = activeStreamInfo.infoHash
                        if (prevHash.isNotBlank() && prevHash in ownedFailoverHashes && prevHash != resolvedInfo.infoHash) {
                            runCatching { bridge.stopStream(prevHash) }
                            ownedFailoverHashes = ownedFailoverHashes - prevHash
                        }
                        if (resolvedInfo.infoHash.isNotBlank() && resolvedInfo.infoHash != initialStreamInfo.infoHash) {
                            ownedFailoverHashes = ownedFailoverHashes + resolvedInfo.infoHash
                        }
                        activeSource = nextSource
                        activeStreamInfo = resolvedInfo
                        liveStats = resolvedInfo
                        onSourceSwitched?.invoke(nextSource, resolvedInfo)
                        return@launch
                    }

                    localFailed = localFailed + nextSource.id
                    failedSourceIds = localFailed
                    if (isCdnTier(nextSource)) {
                        cdnFailCount += 1
                        consecutiveCdnFailures = cdnFailCount
                    }
                }
                if (!isExiting) {
                    Log.w(
                        TAG,
                        "All playback candidates exhausted (tried=$attemptsTried, max=$maxAttempts). Last error: $reason",
                    )
                    isBuffering = false
                    playbackError = reason
                }
            } finally {
                isSwitchingSource = false
            }
        }
    }

    fun switchToOppositeTier() {
        if (isExiting || isSwitchingSource || isPendingResolving) return
        val currentlyCdn = isCdnTier(activeSource)
        val targetLabel = if (currentlyCdn) "P2P" else "CDN"
        val oppositeCandidates = dynamicAvailableSources.filter { candidate ->
            if (currentlyCdn) {
                classifySourceTier(candidate) == SourceTier.P2P
            } else {
                isCdnTier(candidate)
            }
        }
        val rankedOpposite = rankSourcesForPlayback(
            oppositeCandidates,
            preferCdnFirst = !currentlyCdn,
        )
        val nextSource = rankedOpposite.firstOrNull { it.id != activeSource.id }
            ?: rankedOpposite.firstOrNull()
        if (nextSource == null) {
            Log.i(TAG, "CDN/P2P toggle skipped: no $targetLabel candidates available")
            showStatusToast("No $targetLabel streams available")
            showOverlay = true
            lastInteractionTick += 1L
            return
        }

        val currentPos = exoPlayer.currentPosition.coerceAtLeast(0L)
        if (currentPos > 0L) positionMs = currentPos
        manualSourceLocked = true
        lastPlayerSourceId = nextSource.id
        isSwitchingSource = true
        isBuffering = true
        playbackError = null
        forceHlsFallback = false
        p2pRetryAtomic.set(0)
        p2pRetryCount = 0
        hasRenderedFirstFrame = false
        consecutiveCdnFailures = 0
        val qLabel = nextSource.quality.ifBlank { targetLabel }
        Log.i(TAG, "Manual source locked via CDN/P2P toggle: id=${nextSource.id} tier=$targetLabel quality=$qLabel")
        showStatusToast("Switching to $targetLabel · $qLabel…")
        showOverlay = true
        lastInteractionTick += 1L

        scope.launch {
            try {
                val resolvedInfo = startStreamWithTimeout(nextSource)

                if (isExiting) {
                    resolvedInfo?.infoHash?.takeIf { it.isNotBlank() && it != initialStreamInfo.infoHash }?.let { hash ->
                        CoroutineScope(Dispatchers.IO + SupervisorJob()).launch {
                            runCatching { bridge.stopStream(hash) }
                        }
                    }
                    return@launch
                }

                if (resolvedInfo != null && resolvedInfo.streamUrl.isNotBlank()) {
                    val prevHash = activeStreamInfo.infoHash
                    if (prevHash.isNotBlank() && prevHash in ownedFailoverHashes && prevHash != resolvedInfo.infoHash) {
                        runCatching { bridge.stopStream(prevHash) }
                        ownedFailoverHashes = ownedFailoverHashes - prevHash
                    }
                    if (resolvedInfo.infoHash.isNotBlank() && resolvedInfo.infoHash != initialStreamInfo.infoHash) {
                        ownedFailoverHashes = ownedFailoverHashes + resolvedInfo.infoHash
                    }
                    activeSource = nextSource
                    activeStreamInfo = resolvedInfo
                    liveStats = resolvedInfo
                    onSourceSwitched?.invoke(nextSource, resolvedInfo)
                    showStatusToast("Switched to $targetLabel · $qLabel")
                } else {
                    isBuffering = false
                    showStatusToast("Failed to start $targetLabel stream")
                }
            } finally {
                isSwitchingSource = false
            }
        }
    }

    fun playNextEpisode() {
        val target = nextEpisodeTarget ?: return
        val item = mediaItem ?: return
        if (isExiting || isLoadingNextEpisode) return

        isLoadingNextEpisode = true
        isBuffering = true
        activePopover = PlayerPopover.None
        Log.i(TAG, "Loading next episode ${target.subtitle} for ${item.title}")

        scope.launch {
            try {
                val detail = withTimeoutOrNull(START_STREAM_TIMEOUT_MS) {
                    runCatching { bridge.getMediaDetail(item.mediaType, item.id) }
                        .onFailure { if (it is CancellationException) throw it }
                        .getOrNull()
                }
                val imdbIdNext = detail?.imdbId?.takeIf { it.isNotBlank() } ?: resolvedImdbId.takeIf { it.isNotBlank() }
                if (imdbIdNext == null) {
                    Log.w(TAG, "Next episode failed: missing IMDb ID for ${item.id}")
                    isBuffering = false
                    showStatusToast("Failed to load next episode")
                    return@launch
                }
                val lookupTitle = cleanLookupTitle(item.title)
                val streams = withTimeoutOrNull(START_STREAM_TIMEOUT_MS) {
                    runCatching {
                        bridge.resolveStreams(
                            mediaType = item.mediaType,
                            imdbId = imdbIdNext,
                            season = target.season,
                            episode = target.episode,
                            title = lookupTitle,
                            year = item.year.orEmpty(),
                            tmdbId = item.id,
                        )
                    }.onFailure { if (it is CancellationException) throw it }
                        .getOrDefault(emptyList())
                }.orEmpty()
                val ranked = rankSourcesForPlayback(streams, preferCdnFirst = effectivePreferCdnFirst)
                val best = ranked.firstOrNull()
                if (best == null) {
                    Log.w(TAG, "Next episode failed: no streams resolved for ${target.label}")
                    isBuffering = false
                    showStatusToast("No streams found for ${target.label}")
                    return@launch
                }
                val started = startStreamWithTimeout(best)
                if (started == null || started.streamUrl.isBlank()) {
                    Log.w(TAG, "Next episode failed: startStream returned empty for ${best.id}")
                    isBuffering = false
                    showStatusToast("Failed to start ${target.label}")
                    return@launch
                }

                val prevHash = activeStreamInfo.infoHash
                if (prevHash.isNotBlank() && prevHash in ownedFailoverHashes && prevHash != started.infoHash) {
                    runCatching { bridge.stopStream(prevHash) }
                    ownedFailoverHashes = ownedFailoverHashes - prevHash
                }
                if (started.infoHash.isNotBlank() && started.infoHash != initialStreamInfo.infoHash) {
                    ownedFailoverHashes = ownedFailoverHashes + started.infoHash
                }

                if (onSwitchEpisode != null) {
                    manualSourceLocked = false
                    onSwitchEpisode(target.season, target.episode, target.subtitle, best, started)
                } else {
                    dynamicAvailableSources = ranked
                    positionMs = 0L
                    durationMs = 0L
                    bufferedMs = 0L
                    hasRenderedFirstFrame = false
                    forceHlsFallback = false
                    p2pRetryAtomic.set(0)
                    p2pRetryCount = 0
                    consecutiveCdnFailures = 0
                    failedSourceIds = emptySet()
                    manualSourceLocked = false
                    lastPlayerSourceId = best.id
                    activeSeason = target.season
                    activeEpisode = target.episode
                    activeEpisodeSubtitle = target.subtitle
                    activeSource = best
                    activeStreamInfo = started
                    liveStats = started
                    onSourceSwitched?.invoke(best, started)
                }
            } finally {
                isLoadingNextEpisode = false
            }
        }
    }

    // Load or swap MediaSource whenever active stream URL / headers / HLS fallback / retry / attached subtitle changes
    LaunchedEffect(
        activeStreamInfo.streamUrl,
        activeSource.id,
        forceHlsFallback,
        reloadNonce,
        attachedSubtitlePath,
        isPendingResolving,
    ) {
        if (isExiting || isPendingResolving) return@LaunchedEffect
        val targetUrl = activeStreamInfo.streamUrl.ifBlank { activeSource.directUrl.orEmpty() }
        if (targetUrl.isBlank()) {
            Log.w(TAG, "Empty stream URL for source=${activeSource.id}")
            tryFailover("Stream URL unavailable", isFatalUnplayableError = true)
            return@LaunchedEffect
        }
        val subPath = attachedSubtitlePath?.takeIf { it.isNotBlank() && File(it).isFile }
        val baseStreamKey = "$targetUrl|$forceHlsFallback|$reloadNonce"
        val streamKey = "$baseStreamKey|${subPath.orEmpty()}"
        if (preparedStreamKey == streamKey &&
            exoPlayer.playbackState != Player.STATE_IDLE &&
            exoPlayer.playbackState != Player.STATE_ENDED
        ) {
            exoPlayer.playWhenReady = true
            return@LaunchedEffect
        }
        val isSubtitleOnlySwap = preparedBaseStreamKey == baseStreamKey && preparedStreamKey != null
        preparedBaseStreamKey = baseStreamKey
        preparedStreamKey = streamKey
        val tier = classifySourceTier(activeSource)
        val isLocalP2p = isLoopbackStreamUrl(targetUrl) || tier == SourceTier.P2P
        val preservePlay = if (isSubtitleOnlySwap) exoPlayer.playWhenReady else true
        val resumeMs = if (isSubtitleOnlySwap) {
            exoPlayer.currentPosition.coerceAtLeast(0L)
        } else if (positionMs > 5_000L) {
            positionMs
        } else {
            initialPositionMs
        }
        if (!isSubtitleOnlySwap) {
            prepareStartedAtMs = System.currentTimeMillis()
            Log.i(
                TAG,
                "Preparing playback source=${activeSource.id} tier=${tier.label} quality=${activeSource.quality} " +
                    "localP2p=$isLocalP2p retry=$p2pRetryCount hlsFallback=$forceHlsFallback " +
                    "file=${activeStreamInfo.fileName}",
            )
            isBuffering = true
            playbackError = null
        } else {
            Log.i(
                TAG,
                "Merging external subtitle path=$subPath lang=${attachedSubtitleLang.orEmpty()} at ${resumeMs}ms",
            )
        }
        val baseSource = buildMediaSource(
            url = targetUrl,
            headers = if (isLocalP2p) emptyMap() else activeSource.httpHeadersMap(),
            fileNameHint = activeStreamInfo.fileName.ifBlank { activeSource.filename.orEmpty() },
            forceHls = forceHlsFallback,
            isLocalP2p = isLocalP2p,
        )
        val mediaSource = if (subPath != null) {
            val subSource = buildExternalSubtitleMediaSource(
                path = subPath,
                mimeType = attachedSubtitleMime ?: subtitleMimeType(null, subPath),
                langCode = attachedSubtitleLang.orEmpty(),
                label = attachedSubtitleLabel ?: "External",
            )
            MergingMediaSource(baseSource, subSource)
        } else {
            baseSource
        }
        exoPlayer.setMediaSource(mediaSource)
        if (resumeMs > if (isSubtitleOnlySwap) 0L else 5_000L) {
            exoPlayer.seekTo(resumeMs)
        }
        exoPlayer.setPlaybackSpeed(playbackSpeed)
        exoPlayer.playWhenReady = preservePlay
        exoPlayer.prepare()
    }

    // Keep live references for ExoPlayer listener & onDispose so pending-resolve / failover never hit stale closures
    val latestActiveSource by rememberUpdatedState(activeSource)
    val latestActiveStreamInfo by rememberUpdatedState(activeStreamInfo)
    val latestHasRenderedFirstFrame by rememberUpdatedState(hasRenderedFirstFrame)
    val latestIsExiting by rememberUpdatedState(isExiting)
    val latestIsSwitchingSource by rememberUpdatedState(isSwitchingSource)
    val latestPlaybackError by rememberUpdatedState(playbackError)
    val latestUseTunneling by rememberUpdatedState(useTunneling)
    val latestAttemptedTunnelFallback by rememberUpdatedState(attemptedTunnelFallback)
    val latestForceHlsFallback by rememberUpdatedState(forceHlsFallback)
    val latestAttachedSubtitleLabel by rememberUpdatedState(attachedSubtitleLabel)
    val latestSubtitleViewRef by rememberUpdatedState(subtitleViewRef)
    val latestEffectiveSubtitleOffsetMs by rememberUpdatedState(effectiveSubtitleOffsetMs)
    val latestSubtitleAlignment by rememberUpdatedState(subtitleAlignment)
    val latestEffectiveAutoPlayNext by rememberUpdatedState(effectiveAutoPlayNext)
    val latestEffectiveNextEpCountdownSecs by rememberUpdatedState(effectiveNextEpCountdownSecs)
    val latestNextEpisodeTarget by rememberUpdatedState(nextEpisodeTarget)
    val latestNextEpDismissed by rememberUpdatedState(nextEpDismissed)
    val latestDurationMs by rememberUpdatedState(durationMs)
    val latestPrepareStartedAtMs by rememberUpdatedState(prepareStartedAtMs)
    val latestLiveStats by rememberUpdatedState(liveStats)
    val latestOwnedFailoverHashes by rememberUpdatedState(ownedFailoverHashes)
    val latestExitProgressReported by rememberUpdatedState(exitProgressReported)
    val latestTryFailover by rememberUpdatedState<(String, Boolean) -> Unit> { reason, fatal ->
        tryFailover(reason, isFatalUnplayableError = fatal)
    }
    val latestPlayNextEpisode by rememberUpdatedState<() -> Unit> { playNextEpisode() }
    val latestOnProgressUpdate by rememberUpdatedState(onProgressUpdate)

    DisposableEffect(exoPlayer) {
        val listener = object : Player.Listener {
            override fun onAudioSessionIdChanged(sessionId: Int) {
                audioSessionId = sessionId
            }

            override fun onCues(cueGroup: CueGroup) {
                if (latestIsExiting) return
                val raw = cueGroup.cues
                currentRawCues = raw
                val subView = latestSubtitleViewRef ?: return
                val gen = cueGeneration + 1L
                cueGeneration = gen
                val align = latestSubtitleAlignment
                val offsetMs = latestEffectiveSubtitleOffsetMs
                val aligned = transformCuesForAlignment(raw, align)
                if (offsetMs > 0) {
                    val delayMs = offsetMs.toLong()
                    subView.post {
                        if (!latestIsExiting && cueGeneration == gen) {
                            subView.setCues(emptyList())
                        }
                    }
                    scope.launch {
                        delay(delayMs)
                        if (!latestIsExiting && cueGeneration == gen) {
                            subView.setCues(aligned)
                        }
                    }
                } else if (align != "center") {
                    subView.post {
                        if (!latestIsExiting && cueGeneration == gen) {
                            subView.setCues(aligned)
                        }
                    }
                }
            }

            override fun onRenderedFirstFrame() {
                val curSource = latestActiveSource
                if (!latestHasRenderedFirstFrame) {
                    val tier = classifySourceTier(curSource)
                    val startMs = latestPrepareStartedAtMs
                    val elapsedMs = if (startMs > 0L) System.currentTimeMillis() - startMs else -1L
                    Log.i(
                        TAG,
                        "Rendered first frame source=${curSource.id} tier=${tier.label} " +
                            "size=${exoPlayer.videoSize.width}x${exoPlayer.videoSize.height} " +
                            "startupMs=$elapsedMs",
                    )
                }
                hasRenderedFirstFrame = true
                isBuffering = false
                p2pRetryAtomic.set(0)
                p2pRetryCount = 0
                consecutiveCdnFailures = 0
            }

            override fun onVideoSizeChanged(videoSize: VideoSize) {
                if (videoSize.width > 0 && videoSize.height > 0) {
                    videoWidth = videoSize.width
                    videoHeight = videoSize.height
                }
            }

            override fun onIsPlayingChanged(playing: Boolean) {
                if (latestIsExiting) return
                isPlaying = playing
                if (!playing && exoPlayer.duration > 0L) {
                    latestOnProgressUpdate?.invoke(
                        exoPlayer.currentPosition.coerceAtLeast(0L),
                        exoPlayer.duration,
                    )
                }
            }

            override fun onPlaybackStateChanged(playbackState: Int) {
                if (latestIsExiting) return
                isBuffering = playbackState == Player.STATE_BUFFERING
                if (playbackState == Player.STATE_READY) {
                    playbackError = null
                }
                if (exoPlayer.duration > 0L) {
                    durationMs = exoPlayer.duration
                }
                if (playbackState == Player.STATE_ENDED &&
                    latestEffectiveAutoPlayNext &&
                    latestNextEpisodeTarget != null &&
                    !latestNextEpDismissed
                ) {
                    if (latestEffectiveNextEpCountdownSecs <= 0) {
                        latestPlayNextEpisode()
                    } else {
                        nextEpEndedTriggered = true
                        nextEpCountdownRemaining = latestEffectiveNextEpCountdownSecs
                    }
                }
            }

            override fun onTracksChanged(tracks: Tracks) {
                val parsed = extractTrackOptions(
                    tracks = tracks,
                    source = latestActiveSource,
                    ignoreTextLabel = latestAttachedSubtitleLabel,
                )
                audioTrackOptions = parsed.audioOptions
                subtitleTrackOptions = parsed.subtitleOptions
                audioTrackRefs = parsed.audioRefs
                subtitleTrackRefs = parsed.subtitleRefs
                hasEmbeddedTracksSnapshot = true
                embeddedTrackLangs = parsed.subtitleOptions
                    .filter { !it.isOff && it.language.isNotBlank() }
                    .map { normalizeSubLang(it.language) }
                    .toSet()
                detectedVideoCodec = parsed.activeVideoCodec ?: detectedVideoCodec
                detectedAudioCodec = parsed.activeAudioCodec ?: detectedAudioCodec
                if (parsed.activeFrameRate > 0f) {
                    detectedFrameRate = parsed.activeFrameRate
                }
            }

            override fun onPlayerError(error: PlaybackException) {
                if (latestIsExiting) return
                val curSource = latestActiveSource
                val curInfo = latestActiveStreamInfo
                val curRetry = p2pRetryAtomic.get()
                val url = curInfo.streamUrl.ifBlank { curSource.directUrl.orEmpty() }
                val tier = classifySourceTier(curSource)
                val isLocalP2p = isLoopbackStreamUrl(url) || tier == SourceTier.P2P
                val isDeterministicParseCrash = isDeterministicExtractorFailure(error)
                Log.w(
                    TAG,
                    "PlayerError source=${curSource.id} tier=${tier.label} code=${error.errorCodeName} " +
                        "localP2p=$isLocalP2p deterministic=$isDeterministicParseCrash retry=$curRetry/$MAX_P2P_WARMUP_RETRIES msg=${error.message}",
                    error,
                )

                val isRecoverableP2pWarmupError = isLocalP2p &&
                    !isDeterministicParseCrash &&
                    !latestHasRenderedFirstFrame &&
                    curRetry < MAX_P2P_WARMUP_RETRIES &&
                    (
                        error.errorCode == PlaybackException.ERROR_CODE_IO_BAD_HTTP_STATUS ||
                            error.errorCode == PlaybackException.ERROR_CODE_IO_READ_POSITION_OUT_OF_RANGE ||
                            error.errorCode == PlaybackException.ERROR_CODE_IO_UNSPECIFIED ||
                            error.errorCode == PlaybackException.ERROR_CODE_IO_NETWORK_CONNECTION_FAILED ||
                            error.errorCode == PlaybackException.ERROR_CODE_IO_NETWORK_CONNECTION_TIMEOUT ||
                            error.errorCode == PlaybackException.ERROR_CODE_PARSING_CONTAINER_UNSUPPORTED ||
                            error.errorCode == PlaybackException.ERROR_CODE_PARSING_CONTAINER_MALFORMED
                        )

                when {
                    latestUseTunneling && !latestAttemptedTunnelFallback -> {
                        Log.w(TAG, "Disabling tunneled playback and retrying source=${curSource.id}")
                        attemptedTunnelFallback = true
                        useTunneling = false
                        trackSelector.setParameters(
                            trackSelector.buildUponParameters().setTunnelingEnabled(false),
                        )
                        exoPlayer.prepare()
                        exoPlayer.playWhenReady = true
                    }
                    !latestForceHlsFallback &&
                        !isLocalP2p &&
                        error.errorCode == PlaybackException.ERROR_CODE_PARSING_CONTAINER_UNSUPPORTED &&
                        isDirectHttpSource(curSource) -> {
                        Log.w(TAG, "Retrying HTTP/CDN source=${curSource.id} with explicit HLS parser")
                        forceHlsFallback = true
                    }
                    isRecoverableP2pWarmupError -> {
                        val nextRetry = p2pRetryAtomic.incrementAndGet()
                        val backoffMs = 1_500L + (curRetry * 1_000L)
                        p2pRetryCount = nextRetry
                        isBuffering = true
                        playbackError = null
                        Log.w(
                            TAG,
                            "P2P warmup retry $nextRetry/$MAX_P2P_WARMUP_RETRIES in ${backoffMs}ms " +
                                "hash=${curInfo.infoHash} peers=${latestLiveStats.peersLive}",
                        )
                        scope.launch {
                            delay(backoffMs)
                            if (!latestIsExiting && !latestHasRenderedFirstFrame && latestPlaybackError == null && !latestIsSwitchingSource) {
                                reloadNonce += 1
                            }
                        }
                    }
                    else -> {
                        latestTryFailover(
                            "${error.errorCodeName}: ${error.localizedMessage ?: "Playback failed"}",
                            true,
                        )
                    }
                }
            }
        }
        exoPlayer.addListener(listener)
        onDispose {
            val wasExiting = latestIsExiting
            isExiting = true
            isBuffering = false
            isSwitchingSource = false
            isLoadingNextEpisode = false
            if (!latestExitProgressReported) {
                exitProgressReported = true
                runCatching {
                    val finalPos = exoPlayer.currentPosition.coerceAtLeast(0L)
                    val finalDur = exoPlayer.duration.coerceAtLeast(latestDurationMs)
                    if (finalDur > 0L) {
                        latestOnProgressUpdate?.invoke(finalPos, finalDur)
                    }
                }
            }
            exoPlayer.removeListener(listener)
            runCatching { exoPlayer.stop() }
            runCatching { exoPlayer.release() }
            val curInfo = latestActiveStreamInfo
            val hashesToStop = buildSet {
                addAll(latestOwnedFailoverHashes)
                if (!wasExiting && curInfo.infoHash.isNotBlank() && isLoopbackStreamUrl(curInfo.streamUrl)) {
                    add(curInfo.infoHash)
                }
            }
            if (hashesToStop.isNotEmpty()) {
                CoroutineScope(Dispatchers.IO + SupervisorJob()).launch {
                    hashesToStop.forEach { hash -> runCatching { bridge.stopStream(hash) } }
                }
            }
        }
    }

    // Periodic playback position, progress sync & P2P stream telemetry polling
    LaunchedEffect(exoPlayer, activeStreamInfo.infoHash) {
        var tick = 0
        while (!isExiting) {
            positionMs = exoPlayer.currentPosition.coerceAtLeast(0L)
            bufferedMs = exoPlayer.bufferedPosition.coerceAtLeast(positionMs)
            if (exoPlayer.duration > 0L) durationMs = exoPlayer.duration
            val hash = activeStreamInfo.infoHash
            if (hash.isNotBlank() && isLoopbackStreamUrl(activeStreamInfo.streamUrl)) {
                bridge.getStreamStats(hash)?.let { liveStats = it }
            }
            if (tick % 5 == 0 && durationMs > 0L && exoPlayer.isPlaying) {
                onProgressUpdate?.invoke(positionMs, durationMs)
            }
            tick += 1
            delay(1_000L)
        }
    }

    // Auto-failover on zero-frame stall (12s for CDN even if duration > 0; 18s+grace for P2P)
    LaunchedEffect(
        activeSource.id,
        activeStreamInfo.streamUrl,
        hasRenderedFirstFrame,
        isSwitchingSource,
        isPendingResolving,
        manualSourceLocked,
        playbackError,
    ) {
        if (!isExiting && !isPendingResolving && !hasRenderedFirstFrame && !isSwitchingSource && playbackError == null) {
            val tier = classifySourceTier(activeSource)
            val isLocalP2p = isLoopbackStreamUrl(activeStreamInfo.streamUrl) || tier == SourceTier.P2P
            val timeoutMs = if (isLocalP2p) STUCK_BUFFER_TIMEOUT_MS else CDN_STUCK_BUFFER_TIMEOUT_MS
            delay(timeoutMs)
            if (isExiting || isPendingResolving) return@LaunchedEffect
            if (manualSourceLocked) {
                Log.i(TAG, "Manual source locked: skipping silent stall auto-failover for source=${activeSource.id}")
                return@LaunchedEffect
            }
            if (isLocalP2p) {
                val p2pActivelyWarming = liveStats.peersLive > 0 || liveStats.downloadedBytes > 0L
                if (p2pActivelyWarming && !hasRenderedFirstFrame) {
                    Log.i(
                        TAG,
                        "P2P actively warming at ${timeoutMs / 1000}s (peers=${liveStats.peersLive}, bytes=${liveStats.downloadedBytes}); " +
                            "granting extra ${P2P_ACTIVE_EXTRA_WAIT_MS / 1000}s",
                    )
                    delay(P2P_ACTIVE_EXTRA_WAIT_MS)
                    if (isExiting || manualSourceLocked || isPendingResolving) return@LaunchedEffect
                }
                val stuckAtStart = exoPlayer.currentPosition <= 1_000L &&
                    exoPlayer.bufferedPosition <= exoPlayer.currentPosition + 1_500L
                if (!hasRenderedFirstFrame && stuckAtStart && playbackError == null && !isSwitchingSource) {
                    Log.w(
                        TAG,
                        "Zero-frame stall timeout on source=${activeSource.id} tier=${tier.label} " +
                            "peers=${liveStats.peersLive} downloaded=${liveStats.downloadedBytes}",
                    )
                    tryFailover("Stream stalled before first frame (${tier.label})")
                }
            } else {
                // CDN: fail over after 12s with zero rendered frames, even if duration > 0 (e.g. 00:00 / -58:40)
                if (!hasRenderedFirstFrame && playbackError == null && !isSwitchingSource) {
                    Log.w(
                        TAG,
                        "Zero-frame CDN stall timeout (${timeoutMs / 1000}s) on source=${activeSource.id} " +
                            "tier=${tier.label} dur=${exoPlayer.duration} buf=${exoPlayer.bufferedPosition}",
                    )
                    tryFailover("CDN stream stalled before first frame")
                }
            }
        }
    }

    // Auto-countdown Up Next episode card in final N seconds or on playback ended
    LaunchedEffect(
        positionMs,
        durationMs,
        effectiveAutoPlayNext,
        effectiveNextEpCountdownSecs,
        nextEpisodeTarget,
        nextEpDismissed,
        nextEpEndedTriggered,
        isExiting,
    ) {
        val target = nextEpisodeTarget
        if (target == null || !effectiveAutoPlayNext || nextEpDismissed || isExiting) {
            nextEpCountdownRemaining = -1
            return@LaunchedEffect
        }
        if (!nextEpEndedTriggered && durationMs > 30_000L && effectiveNextEpCountdownSecs > 0) {
            val remainingSec = ((durationMs - positionMs).coerceAtLeast(0L) / 1_000L).toInt()
            if (remainingSec in 1..effectiveNextEpCountdownSecs) {
                nextEpCountdownRemaining = remainingSec
            } else if (remainingSec > effectiveNextEpCountdownSecs) {
                nextEpCountdownRemaining = -1
            }
        }
    }

    LaunchedEffect(nextEpEndedTriggered, nextEpDismissed, effectiveAutoPlayNext, isExiting) {
        if (nextEpEndedTriggered && effectiveAutoPlayNext && !nextEpDismissed && nextEpisodeTarget != null && !isExiting) {
            while (nextEpCountdownRemaining > 0 && !isExiting && !nextEpDismissed) {
                delay(1_000L)
                nextEpCountdownRemaining -= 1
            }
            if (!isExiting && !nextEpDismissed && nextEpCountdownRemaining == 0) {
                playNextEpisode()
            }
        }
    }

    // Clear transient scrub preview badge
    LaunchedEffect(lastScrubTick) {
        if (lastScrubTick > 0L) {
            isScrubbing = true
            delay(SCRUB_PREVIEW_DURATION_MS)
            isScrubbing = false
        }
    }

    // Clear center instant seek toast after brief dwell
    LaunchedEffect(seekToastTick) {
        if (seekToastTick > 0L) {
            delay(SEEK_TOAST_DURATION_MS)
            seekToastDeltaSec = 0
        }
    }

    // Clear transient CDN/P2P / lock status toast
    LaunchedEffect(statusToastTick) {
        if (statusToastTick > 0L) {
            delay(STATUS_TOAST_DURATION_MS)
            statusToastText = null
        }
    }

    // Auto-hide OSD after configured delay (4s default) while playing and no popover open
    LaunchedEffect(showOverlay, isPlaying, activePopover, isScrubbing, lastInteractionTick) {
        if (showOverlay && isPlaying && activePopover == PlayerPopover.None && !isScrubbing) {
            delay(effectiveOsdHideMs)
            showOverlay = false
            runCatching { rootFocusRequester.requestFocus() }
        }
    }

    // Deterministic trigger focus restoration when any popover closes
    LaunchedEffect(activePopover, pendingRestorePopover) {
        if (activePopover == PlayerPopover.None && pendingRestorePopover != null) {
            val target = pendingRestorePopover
            pendingRestorePopover = null
            val requester = when (target) {
                PlayerPopover.AudioSubtitles -> audioSubsRequester
                PlayerPopover.VideoQuality -> qualityRequester
                PlayerPopover.Speed -> speedRequester
                PlayerPopover.Stats -> statsRequester
                else -> playPauseRequester
            }
            withFrameNanos { }
            withFrameNanos { }
            val restored = runCatching { requester.requestFocus() }.isSuccess
            if (!restored) {
                withFrameNanos { }
                runCatching { requester.requestFocus() }
            }
        }
    }

    LaunchedEffect(Unit) {
        withFrameNanos { }
        withFrameNanos { }
        runCatching { playPauseRequester.requestFocus() }
    }

    LaunchedEffect(showOverlay) {
        if (showOverlay && activePopover == PlayerPopover.None && rootHasFocus) {
            withFrameNanos { }
            withFrameNanos { }
            runCatching { playPauseRequester.requestFocus() }
        }
    }

    fun bumpOverlay() {
        showOverlay = true
        lastInteractionTick += 1L
    }

    fun closePopover() {
        val prev = activePopover
        if (prev == PlayerPopover.None) return
        activePopover = PlayerPopover.None
        pendingRestorePopover = prev
        bumpOverlay()
    }

    fun togglePopover(target: PlayerPopover) {
        if (activePopover == target) {
            closePopover()
        } else {
            activePopover = target
            bumpOverlay()
        }
    }

    fun togglePlayPause() {
        if (exoPlayer.isPlaying) exoPlayer.pause() else exoPlayer.play()
        bumpOverlay()
    }

    fun seekBy(deltaMs: Long, keepOsdHidden: Boolean) {
        val basePos = if (isScrubbing && scrubPreviewMs > 0L) scrubPreviewMs else exoPlayer.currentPosition
        val target = (basePos + deltaMs).coerceAtLeast(0L)
        val clamped = if (durationMs > 0L) target.coerceAtMost(durationMs) else target
        exoPlayer.seekTo(clamped)
        positionMs = clamped
        scrubPreviewMs = clamped

        if (keepOsdHidden && !showOverlay) {
            val stepSecs = (deltaMs / 1_000L).toInt()
            // Accumulate rapid consecutive taps in the same direction
            seekToastDeltaSec = if ((seekToastDeltaSec < 0 && stepSecs < 0) || (seekToastDeltaSec > 0 && stepSecs > 0)) {
                seekToastDeltaSec + stepSecs
            } else {
                stepSecs
            }
            seekToastTargetMs = clamped
            seekToastTick += 1L
        } else {
            lastScrubTick += 1L
            bumpOverlay()
        }
    }

    fun applyQualityCap(opt: QualityOption) {
        selectedQualityKey = opt.key
        val isAuto = opt.key.equals("auto", ignoreCase = true)
        manualSourceLocked = !isAuto
        if (isAuto) {
            Log.i(TAG, "Manual lock cleared (Auto quality selected)")
            showStatusToast("Quality set to Auto")
        } else {
            Log.i(TAG, "Manual quality locked: ${opt.key}")
            showStatusToast("Quality locked · ${opt.label}")
        }
        trackSelector.setParameters(
            applyQualityToBuilder(
                builder = trackSelector.buildUponParameters(),
                qualityKey = opt.key,
                autoCapToScreen = effectiveAutoCapQuality,
                screenMaxWidth = screenMaxSize.first,
                screenMaxHeight = screenMaxSize.second,
            ),
        )
        persistSettings { it.copy(defaultQuality = opt.key) }
        closePopover()
    }

    fun selectAudioTrack(option: AudioTrackOption) {
        manualAudioSelected = true
        val ref = audioTrackRefs[option.id]
        if (ref != null) {
            trackSelector.setParameters(
                trackSelector.buildUponParameters()
                    .setOverrideForType(TrackSelectionOverride(ref.group.mediaTrackGroup, ref.trackIndex)),
            )
        }
        audioTrackOptions = audioTrackOptions.map { it.copy(isSelected = it.id == option.id) }
        bumpOverlay()
    }

    fun selectExternalSubtitle(sub: ExternalSubtitleItem) {
        manualSubSelected = true
        showStatusToast("Loading ${sub.langName.ifBlank { sub.langCode }} subtitle…")
        bumpOverlay()
        scope.launch {
            val cacheKey = buildSubCacheKey(sub)
            val localPath = runCatching { bridge.downloadSubtitleToCache(sub.url, cacheKey) }
                .onFailure { if (it is CancellationException) throw it }
                .getOrNull()
            if (isExiting) return@launch
            if (localPath.isNullOrBlank() || !File(localPath).isFile) {
                showStatusToast("Subtitle download failed")
                return@launch
            }
            Log.i(
                TAG,
                "Attaching external subtitle id=${sub.id} lang=${sub.langCode} " +
                    "provider=${sub.provider} synced=${sub.isSynced} path=$localPath",
            )
            attachedSubtitleMime = subtitleMimeType(sub.format, localPath)
            attachedSubtitleLang = normalizeSubLang(sub.langCode)
            attachedSubtitleLabel = sub.displayName.ifBlank { sub.langName }
            activeExternalSubId = sub.id
            attachedSubtitlePath = localPath
            trackSelector.setParameters(
                trackSelector.buildUponParameters()
                    .setTrackTypeDisabled(C.TRACK_TYPE_TEXT, false)
                    .clearOverridesOfType(C.TRACK_TYPE_TEXT),
            )
            val badge = buildString {
                append(sub.langName.ifBlank { sub.langCode })
                append(" · ")
                append(sub.provider)
                if (sub.isSynced) append(" · Synced")
            }
            showStatusToast(badge)
        }
    }

    fun selectSubtitleTrack(option: SubtitleTrackOption) {
        if (option.id.startsWith("ext:")) {
            val extId = option.id.removePrefix("ext:")
            val ext = externalSubtitles.firstOrNull { it.id == extId }
            if (ext != null) {
                selectExternalSubtitle(ext)
                return
            }
        }
        manualSubSelected = true
        activeExternalSubId = null
        val builder = trackSelector.buildUponParameters()
        if (option.isOff) {
            builder.setTrackTypeDisabled(C.TRACK_TYPE_TEXT, true)
                .clearOverridesOfType(C.TRACK_TYPE_TEXT)
        } else {
            builder.setTrackTypeDisabled(C.TRACK_TYPE_TEXT, false)
            val ref = subtitleTrackRefs[option.id]
            if (ref != null) {
                builder.setOverrideForType(TrackSelectionOverride(ref.group.mediaTrackGroup, ref.trackIndex))
            }
        }
        trackSelector.setParameters(builder)
        subtitleTrackOptions = subtitleTrackOptions.map { it.copy(isSelected = it.id == option.id) }
        bumpOverlay()
    }

    // Strict system Back handling
    BackHandler(enabled = activePopover != PlayerPopover.None) {
        closePopover()
    }
    BackHandler(enabled = activePopover == PlayerPopover.None) {
        handleExit()
    }

    val tier = remember(activeSource) { classifySourceTier(activeSource) }
    val currentlyOnCdn = remember(activeSource) { isCdnTier(activeSource) }
    val oppositeTierCount = remember(dynamicAvailableSources, currentlyOnCdn) {
        dynamicAvailableSources.count { candidate ->
            if (currentlyOnCdn) classifySourceTier(candidate) == SourceTier.P2P else isCdnTier(candidate)
        }
    }
    val tierToggleLabel = remember(tier, currentlyOnCdn, isSwitchingSource, strings) {
        when {
            isSwitchingSource -> "…"
            currentlyOnCdn -> strings.playerCdn
            tier == SourceTier.Debrid -> "Debrid"
            else -> strings.playerP2p
        }
    }
    val popoverOpen = activePopover != PlayerPopover.None

    val displayAudioTracks = remember(audioTrackOptions, activeSource) {
        audioTrackOptions.ifEmpty {
            listOf(
                AudioTrackOption(
                    id = "fallback_orig",
                    label = "Original",
                    language = "und",
                    channels = activeSource.audio ?: "2.0",
                    isSelected = true,
                ),
            )
        }
    }
    val preferredLangOrder = remember(effectivePreferredSubLang, settings?.subtitleListLanguages) {
        buildList {
            val pref = normalizeSubLang(effectivePreferredSubLang)
            if (pref.isNotBlank() && pref != "off") add(pref)
            settings?.subtitleListLanguages.orEmpty().forEach { lang ->
                val norm = normalizeSubLang(lang)
                if (norm.isNotBlank() && norm !in this) add(norm)
            }
        }
    }
    val mergedSubtitlesBundle = remember(
        subtitleTrackOptions,
        externalSubtitles,
        activeExternalSubId,
        preferredLangOrder,
        strings,
    ) {
        val trailing = mutableMapOf<String, String>()
        val offTrack = SubtitleTrackOption(
            id = "sub_off",
            label = strings.playerOff,
            language = "",
            isOff = true,
            isSelected = activeExternalSubId == null && subtitleTrackOptions.none { !it.isOff && it.isSelected },
        )
        val embeddedRows = subtitleTrackOptions
            .filter { !it.isOff }
            .map { track ->
                val id = track.id
                trailing[id] = "Embedded"
                track.copy(isSelected = activeExternalSubId == null && track.isSelected)
            }

        val activeExtLang = externalSubtitles
            .firstOrNull { it.id == activeExternalSubId }
            ?.let { normalizeSubLang(it.langCode) }

        val groupedExt = externalSubtitles
            .groupBy { normalizeSubLang(it.langCode) }
            .entries
            .sortedWith(
                compareBy<Map.Entry<String, List<ExternalSubtitleItem>>> { entry ->
                    val idx = preferredLangOrder.indexOf(entry.key)
                    if (idx >= 0) idx else Int.MAX_VALUE
                }.thenBy { entry ->
                    entry.value.firstOrNull()?.langName?.lowercase(Locale.US) ?: entry.key
                },
            )
            .map { (normLang, list) ->
                val top = list.sortedWith(
                    compareByDescending<ExternalSubtitleItem> { if (it.isSynced) 1 else 0 }
                        .thenByDescending { it.score },
                ).first()
                val activeInLang = activeExternalSubId != null && activeExtLang == normLang
                val rowId = "ext:${top.id}"
                val langLabel = top.langName.ifBlank {
                    Locale(top.langCode).displayLanguage.replaceFirstChar { it.uppercase() }
                }
                val shortProv = shortProviderLabel(top.provider)
                trailing[rowId] = if (top.isSynced) "Synced · $shortProv" else shortProv
                SubtitleTrackOption(
                    id = rowId,
                    label = langLabel,
                    language = top.langCode,
                    isOff = false,
                    isSelected = activeInLang,
                )
            }

        (listOf(offTrack) + embeddedRows + groupedExt) to trailing
    }
    val displaySubtitleTracks = mergedSubtitlesBundle.first
    val subtitleTrailingLabels = mergedSubtitlesBundle.second

    val subtitleVariants = remember(externalSubtitles, activeExternalSubId, preferredLangOrder) {
        if (externalSubtitles.isEmpty()) {
            emptyList()
        } else {
            val activeLang = externalSubtitles
                .firstOrNull { it.id == activeExternalSubId }
                ?.let { normalizeSubLang(it.langCode) }
            externalSubtitles
                .sortedWith(
                    compareBy<ExternalSubtitleItem> { sub ->
                        val norm = normalizeSubLang(sub.langCode)
                        when {
                            activeLang != null && norm == activeLang -> -1
                            else -> {
                                val idx = preferredLangOrder.indexOf(norm)
                                if (idx >= 0) idx else Int.MAX_VALUE
                            }
                        }
                    }.thenByDescending { if (it.isSynced) 1 else 0 }
                        .thenByDescending { it.score },
                )
                .take(24)
                .map { sub ->
                    val langLabel = sub.langName.ifBlank {
                        Locale(sub.langCode).displayLanguage.replaceFirstChar { it.uppercase() }
                    }
                    val parts = buildList {
                        add(langLabel)
                        add(sub.provider)
                        if (sub.isSynced) add("Synced")
                        if (sub.isSdh) add("SDH")
                    }
                    SubtitleVariant(
                        id = sub.id,
                        label = parts.joinToString(" · "),
                        url = sub.url,
                        isSelected = activeExternalSubId == sub.id,
                    )
                }
        }
    }

    val formatTagText = remember(activeSource, tier, videoHeight, manualSourceLocked) {
        val res = when {
            videoHeight >= 2000 -> "4K"
            videoHeight >= 1400 -> "1440p"
            videoHeight >= 1000 -> "1080p"
            videoHeight >= 700 -> "720p"
            else -> activeSource.quality.ifBlank { "HD" }
        }
        listOfNotNull(
            res,
            activeSource.hdr?.takeIf { it.isNotBlank() },
            tier.label,
            if (manualSourceLocked) "Locked" else null,
        ).joinToString(" · ")
    }

    val bufferingStatusText = remember(
        isPendingResolving,
        pendingStatusText,
        isSwitchingSource,
        isLoadingNextEpisode,
        activeSource,
        tier,
        liveStats.peersLive,
        liveStats.downloadSpeedMbps,
        p2pRetryCount,
        strings,
    ) {
        when {
            isPendingResolving -> pendingStatusText
            isLoadingNextEpisode -> "${strings.playerNextEpisode}…"
            isSwitchingSource -> "${strings.playerSwitchingTo}…"
            tier == SourceTier.P2P && liveStats.peersLive > 0 && liveStats.downloadSpeedMbps > 0.05 ->
                String.format(
                    Locale.US,
                    "%s · %s · %d %s · %.1f Mbps",
                    activeSource.quality,
                    strings.playerP2p,
                    liveStats.peersLive,
                    if (liveStats.peersLive == 1) "peer" else "peers",
                    liveStats.downloadSpeedMbps,
                )
            tier == SourceTier.P2P && liveStats.peersLive > 0 ->
                "${activeSource.quality} · ${strings.playerP2p} · ${liveStats.peersLive} ${if (liveStats.peersLive == 1) "peer" else "peers"}"
            tier == SourceTier.P2P && p2pRetryCount > 0 ->
                "Warming ${strings.playerP2p}…"
            tier == SourceTier.P2P ->
                "${strings.playerBuffering} · ${activeSource.quality} · ${strings.playerP2p}"
            else ->
                "${strings.playerBuffering} · ${activeSource.quality} · ${tier.label}"
        }
    }

    val qualityLabel = when (selectedQualityKey) {
        "4k" -> "4K"
        "1440p" -> "1440p"
        "1080p" -> "1080p"
        "720p" -> "720p"
        else -> activeSource.quality.ifBlank { strings.playerAuto }
    }
    val speedLabel = formatSpeedLabel(playbackSpeed)

    val streamStatsSnapshot = remember(
        tier,
        activeSource,
        activeStreamInfo,
        videoWidth,
        videoHeight,
        detectedVideoCodec,
        detectedAudioCodec,
        detectedFrameRate,
        bufferedMs,
        positionMs,
        useTunneling,
        liveStats,
    ) {
        PlayerStreamStats(
            tierLabel = tier.label,
            providerLabel = activeSource.httpBackendName?.takeIf { it.isNotBlank() } ?: activeSource.provider,
            resolutionLabel = if (videoWidth > 0 && videoHeight > 0) "${videoWidth}×${videoHeight}" else activeSource.quality,
            videoCodecLabel = detectedVideoCodec ?: activeSource.codec.orEmpty(),
            audioCodecLabel = detectedAudioCodec ?: activeSource.audio.orEmpty(),
            frameRateLabel = if (detectedFrameRate > 1f) String.format(Locale.US, "%.2f fps", detectedFrameRate) else null,
            hdrLabel = activeSource.hdr,
            bufferedAheadSecs = ((bufferedMs - positionMs).coerceAtLeast(0L) / 1_000L).toInt(),
            tunnelingEnabled = useTunneling,
            isP2p = tier == SourceTier.P2P,
            peersLive = liveStats.peersLive,
            speedMbps = liveStats.downloadSpeedMbps,
            downloadedMb = liveStats.downloadedBytes / (1024.0 * 1024.0),
            progressPct = liveStats.progressPct,
            fileName = activeStreamInfo.fileName.ifBlank { activeSource.filename ?: activeSource.title },
        )
    }

    Box(
        modifier = Modifier
            .fillMaxSize()
            .background(VelvetPureBlack)
            .onPreviewKeyEvent { event ->
                val native = event.nativeKeyEvent
                if (native.action != KeyEvent.ACTION_DOWN) return@onPreviewKeyEvent false

                // When any popover is open, Back/Escape/Backspace (and D-pad Left on Stats) closes it
                if (popoverOpen) {
                    return@onPreviewKeyEvent when (native.keyCode) {
                        KeyEvent.KEYCODE_BACK,
                        KeyEvent.KEYCODE_ESCAPE,
                        KeyEvent.KEYCODE_DEL,
                        -> {
                            closePopover()
                            true
                        }
                        KeyEvent.KEYCODE_DPAD_LEFT -> {
                            if (activePopover == PlayerPopover.Stats) {
                                closePopover()
                                true
                            } else {
                                false
                            }
                        }
                        else -> false
                    }
                }

                when (native.keyCode) {
                    KeyEvent.KEYCODE_BACK,
                    KeyEvent.KEYCODE_ESCAPE,
                    KeyEvent.KEYCODE_DEL,
                    -> {
                        handleExit()
                        true
                    }
                    KeyEvent.KEYCODE_MEDIA_PLAY_PAUSE,
                    KeyEvent.KEYCODE_SPACE,
                    -> {
                        togglePlayPause()
                        true
                    }
                    KeyEvent.KEYCODE_MEDIA_PLAY -> {
                        exoPlayer.play()
                        bumpOverlay()
                        true
                    }
                    KeyEvent.KEYCODE_MEDIA_PAUSE -> {
                        exoPlayer.pause()
                        bumpOverlay()
                        true
                    }
                    KeyEvent.KEYCODE_MEDIA_REWIND -> {
                        seekBy(-effectiveSeekStepMs, keepOsdHidden = !showOverlay)
                        true
                    }
                    KeyEvent.KEYCODE_MEDIA_FAST_FORWARD -> {
                        seekBy(effectiveSeekStepMs, keepOsdHidden = !showOverlay)
                        true
                    }
                    KeyEvent.KEYCODE_DPAD_CENTER,
                    KeyEvent.KEYCODE_ENTER,
                    KeyEvent.KEYCODE_NUMPAD_ENTER,
                    -> {
                        if (!showOverlay || rootHasFocus || scrubFocused) {
                            togglePlayPause()
                            true
                        } else {
                            false
                        }
                    }
                    KeyEvent.KEYCODE_DPAD_LEFT -> {
                        if (!showOverlay) {
                            // Instant scrub without clutter when OSD hidden!
                            seekBy(-effectiveSeekStepMs, keepOsdHidden = true)
                            true
                        } else if (scrubFocused || rootHasFocus) {
                            seekBy(-effectiveSeekStepMs, keepOsdHidden = false)
                            true
                        } else {
                            lastInteractionTick += 1L
                            false
                        }
                    }
                    KeyEvent.KEYCODE_DPAD_RIGHT -> {
                        if (!showOverlay) {
                            seekBy(effectiveSeekStepMs, keepOsdHidden = true)
                            true
                        } else if (scrubFocused || rootHasFocus) {
                            seekBy(effectiveSeekStepMs, keepOsdHidden = false)
                            true
                        } else {
                            lastInteractionTick += 1L
                            false
                        }
                    }
                    KeyEvent.KEYCODE_DPAD_UP,
                    KeyEvent.KEYCODE_DPAD_DOWN,
                    -> {
                        if (!showOverlay) {
                            bumpOverlay()
                            scope.launch {
                                withFrameNanos { }
                                withFrameNanos { }
                                runCatching {
                                    if (native.keyCode == KeyEvent.KEYCODE_DPAD_UP) {
                                        scrubBarRequester.requestFocus()
                                    } else {
                                        playPauseRequester.requestFocus()
                                    }
                                }
                            }
                            true
                        } else if (rootHasFocus) {
                            bumpOverlay()
                            runCatching { playPauseRequester.requestFocus() }
                            true
                        } else {
                            lastInteractionTick += 1L
                            false
                        }
                    }
                    else -> false
                }
            },
    ) {
        // Background video + focusable player chrome (strictly focus-blocked whenever ANY popover is open)
        Box(
            modifier = Modifier
                .fillMaxSize()
                .velvetBlockFocusWhen(popoverOpen),
        ) {
            // Hidden focus anchor when OSD auto-hides so D-pad events always route cleanly
            Box(
                modifier = Modifier
                    .size(1.dp)
                    .focusRequester(rootFocusRequester)
                    .onFocusChanged { rootHasFocus = it.isFocused }
                    .focusable(),
            )

            // Hardware SurfaceView + live-styled SubtitleView
            AndroidView(
                factory = { ctx ->
                    (LayoutInflater.from(ctx).inflate(R.layout.view_exo_player, null) as PlayerView).apply {
                        player = exoPlayer
                        keepScreenOn = true
                        subtitleViewRef = subtitleView
                        subtitleView?.let { sv ->
                            applySubtitleStylingToView(
                                subView = sv,
                                fontSizeSp = subtitleFontSize,
                                colorHex = subtitleColorHex,
                                fontStyle = subtitleFontStyle,
                                edgeStyle = subtitleEdgeStyle,
                                bgOpacityPct = subtitleBgOpacity,
                                outlineSize = subtitleOutlineSize,
                                verticalMarginPx = subtitleVerticalMargin,
                            )
                        }
                    }
                },
                update = { view ->
                    if (view.player !== exoPlayer) {
                        view.player = exoPlayer
                    }
                    if (subtitleViewRef !== view.subtitleView) {
                        subtitleViewRef = view.subtitleView
                    }
                    view.subtitleView?.let { sv ->
                        applySubtitleStylingToView(
                            subView = sv,
                            fontSizeSp = subtitleFontSize,
                            colorHex = subtitleColorHex,
                            fontStyle = subtitleFontStyle,
                            edgeStyle = subtitleEdgeStyle,
                            bgOpacityPct = subtitleBgOpacity,
                            outlineSize = subtitleOutlineSize,
                            verticalMarginPx = subtitleVerticalMargin,
                        )
                    }
                },
                onRelease = { view ->
                    subtitleViewRef = null
                    view.player = null
                },
                modifier = Modifier.fillMaxSize(),
            )

            // Live Performance HUD overlay (settings.perfHud)
            if (!isExiting && effectivePerfHud) {
                Box(
                    modifier = Modifier
                        .align(Alignment.TopStart)
                        .padding(start = 36.dp, top = 74.dp)
                        .clip(RoundedCornerShape(8.dp))
                        .background(Color(0xA6000000))
                        .padding(horizontal = 10.dp, vertical = 6.dp),
                ) {
                    val fpsText = if (detectedFrameRate > 1f) {
                        String.format(Locale.US, " · %.1ffps", detectedFrameRate)
                    } else ""
                    val bufSec = ((bufferedMs - positionMs).coerceAtLeast(0L) / 1_000L)
                    val p2pExtra = if (tier == SourceTier.P2P) {
                        String.format(Locale.US, " · %dp %.1fMbps", liveStats.peersLive, liveStats.downloadSpeedMbps)
                    } else ""
                    val resText = if (videoWidth > 0 && videoHeight > 0) "${videoWidth}×${videoHeight}" else activeSource.quality
                    Text(
                        text = "$resText · ${detectedVideoCodec ?: activeSource.codec.orEmpty().ifBlank { "Auto" }}$fpsText · Buf +${bufSec}s · ${tier.label}$p2pExtra",
                        color = VelvetFg.copy(alpha = 0.90f),
                        fontSize = 10.sp,
                        fontWeight = FontWeight.Medium,
                        maxLines = 1,
                    )
                }
            }

            // Frosted Up Next countdown card (settings.autoPlayNext + nextEpCountdownSecs)
            val upNextTarget = nextEpisodeTarget
            AnimatedVisibility(
                visible = !isExiting &&
                    !popoverOpen &&
                    !isLoadingNextEpisode &&
                    upNextTarget != null &&
                    nextEpCountdownRemaining >= 0 &&
                    !nextEpDismissed,
                enter = fadeIn(tween(180, easing = VelvetEaseOut)) +
                    slideInVertically(tween(200, easing = VelvetEaseOut)) { it / 6 },
                exit = fadeOut(tween(140, easing = VelvetEaseOut)),
                modifier = Modifier
                    .align(Alignment.BottomEnd)
                    .padding(end = 36.dp, bottom = if (showOverlay) 128.dp else 44.dp),
            ) {
                if (upNextTarget != null) {
                    LaunchedEffect(upNextTarget.label, nextEpEndedTriggered) {
                        if (nextEpEndedTriggered) {
                            withFrameNanos { }
                            runCatching { upNextPlayRequester.requestFocus() }
                        }
                    }
                    VelvetFrostedPopover(
                        blurDp = 24.dp,
                        shape = RoundedCornerShape(14.dp),
                    ) {
                        Column(
                            modifier = Modifier
                                .width(272.dp)
                                .padding(horizontal = 16.dp, vertical = 14.dp),
                            verticalArrangement = Arrangement.spacedBy(8.dp),
                        ) {
                            Text(
                                text = "${strings.playerUpNext} · ${nextEpCountdownRemaining}s",
                                color = VelvetMuted,
                                fontSize = 11.sp,
                                fontWeight = FontWeight.Medium,
                                maxLines = 1,
                            )
                            Text(
                                text = upNextTarget.subtitle,
                                color = VelvetFg,
                                fontSize = 14.sp,
                                fontWeight = FontWeight.SemiBold,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                            Row(
                                horizontalArrangement = Arrangement.spacedBy(8.dp),
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                OsdControlButton(
                                    icon = VelvetIcons.Play,
                                    label = strings.playerPlay,
                                    active = true,
                                    onClick = {
                                        nextEpEndedTriggered = false
                                        nextEpCountdownRemaining = -1
                                        playNextEpisode()
                                    },
                                    modifier = Modifier.focusRequester(upNextPlayRequester),
                                )
                                OsdControlButton(
                                    label = strings.playerCancel,
                                    active = false,
                                    onClick = {
                                        nextEpDismissed = true
                                        nextEpEndedTriggered = false
                                        nextEpCountdownRemaining = -1
                                    },
                                )
                            }
                        }
                    }
                }
            }

            // Sleek minimal tapered 2.2dp white arc spinner + single-line quiet status text
            AnimatedVisibility(
                visible = !isExiting && (isPendingResolving || isBuffering || isSwitchingSource || isLoadingNextEpisode) && playbackError == null,
                enter = fadeIn(tween(180, easing = VelvetEaseOut)),
                exit = fadeOut(tween(140, easing = VelvetEaseOut)),
                modifier = Modifier.align(Alignment.Center),
            ) {
                Column(
                    horizontalAlignment = Alignment.CenterHorizontally,
                    verticalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    VelvetArcSpinner(
                        size = 42.dp,
                        strokeWidth = 2.2.dp,
                        color = VelvetFg,
                    )
                    Text(
                        text = bufferingStatusText,
                        color = VelvetMuted.copy(alpha = 0.85f),
                        fontSize = 12.sp,
                        fontWeight = FontWeight.Normal,
                        maxLines = 1,
                    )
                }
            }

            // Center visual seek feedback toast (↺ -10s / ↻ +10s) when scrubbing while OSD is hidden
            AnimatedVisibility(
                visible = seekToastDeltaSec != 0 && !showOverlay && playbackError == null,
                enter = fadeIn(tween(120, easing = VelvetEaseOut)) +
                    scaleIn(initialScale = 0.92f, animationSpec = tween(140, easing = VelvetEaseOut)),
                exit = fadeOut(tween(180, easing = VelvetEaseOut)) +
                    scaleOut(targetScale = 0.96f, animationSpec = tween(160)),
                modifier = Modifier.align(Alignment.Center),
            ) {
                val isForward = seekToastDeltaSec > 0
                val deltaText = if (isForward) "+${seekToastDeltaSec}s" else "${seekToastDeltaSec}s"
                VelvetFrostedPopover(
                    blurDp = 20.dp,
                    shape = RoundedCornerShape(14.dp),
                ) {
                    Row(
                        modifier = Modifier.padding(horizontal = 20.dp, vertical = 12.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(10.dp),
                    ) {
                        Image(
                            imageVector = if (isForward) VelvetIcons.Forward10 else VelvetIcons.Replay10,
                            contentDescription = null,
                            modifier = Modifier.size(20.dp),
                            colorFilter = ColorFilter.tint(VelvetFg),
                        )
                        Column {
                            Text(
                                text = deltaText,
                                color = VelvetFg,
                                fontSize = 16.sp,
                                fontWeight = FontWeight.SemiBold,
                                maxLines = 1,
                            )
                            Text(
                                text = formatDuration(seekToastTargetMs),
                                color = VelvetMuted,
                                fontSize = 11.sp,
                                maxLines = 1,
                            )
                        }
                    }
                }
            }

            // Transient status toast (CDN/P2P switch, quality lock, fatal recovery)
            AnimatedVisibility(
                visible = !isExiting && statusToastText != null,
                enter = fadeIn(tween(140, easing = VelvetEaseOut)) +
                    slideInVertically(tween(160, easing = VelvetEaseOut)) { -it / 4 },
                exit = fadeOut(tween(160, easing = VelvetEaseOut)),
                modifier = Modifier
                    .align(Alignment.TopCenter)
                    .padding(top = 64.dp),
            ) {
                statusToastText?.let { msg ->
                    VelvetFrostedPopover(
                        blurDp = 20.dp,
                        shape = RoundedCornerShape(PillRadius),
                    ) {
                        Text(
                            text = msg,
                            color = VelvetFg,
                            fontSize = 12.sp,
                            fontWeight = FontWeight.Medium,
                            maxLines = 1,
                            modifier = Modifier.padding(horizontal = 16.dp, vertical = 7.dp),
                        )
                    }
                }
            }

            // Clean frosted monochrome error state when all candidates fail
            if (!isExiting) {
                playbackError?.let { err ->
                VelvetFrostedPopover(
                    blurDp = 24.dp,
                    modifier = Modifier
                        .align(Alignment.Center)
                        .padding(horizontal = 36.dp),
                ) {
                    Column(
                        modifier = Modifier.padding(horizontal = 24.dp, vertical = 20.dp),
                        horizontalAlignment = Alignment.CenterHorizontally,
                        verticalArrangement = Arrangement.spacedBy(10.dp),
                    ) {
                        Text(
                            text = "Unable to play stream",
                            color = VelvetFg,
                            fontSize = 16.sp,
                            fontWeight = FontWeight.SemiBold,
                        )
                        Text(
                            text = err,
                            color = VelvetMuted,
                            fontSize = 12.sp,
                            maxLines = 2,
                            overflow = TextOverflow.Ellipsis,
                        )
                        Spacer(Modifier.height(2.dp))
                        Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                            OsdControlButton(
                                label = "Retry",
                                active = false,
                                onClick = {
                                    playbackError = null
                                    attemptIndex = 0
                                    p2pRetryAtomic.set(0)
                                    p2pRetryCount = 0
                                    hasRenderedFirstFrame = false
                                    forceHlsFallback = false
                                    isBuffering = true
                                    reloadNonce += 1
                                },
                            )
                            if (onOpenSourceChooser != null) {
                                OsdControlButton(
                                    icon = VelvetIcons.Sources,
                                    label = strings.detailSources,
                                    active = false,
                                    onClick = {
                                        playbackError = null
                                        awaitingSourceChooserPick = true
                                        onOpenSourceChooser()
                                    },
                                )
                            }
                            OsdControlButton(
                                label = strings.playerClose,
                                active = false,
                                onClick = ::handleExit,
                            )
                        }
                    }
                }
            }
            }

            // Top feathered gradient + quiet Title / Episode header + subtle format/source tag
            AnimatedVisibility(
                visible = showOverlay || popoverOpen,
                enter = fadeIn(tween(160, easing = VelvetEaseOut)) +
                    slideInVertically(tween(180, easing = VelvetEaseOut)) { -it / 5 },
                exit = fadeOut(tween(200, easing = VelvetEaseOut)) +
                    slideOutVertically(tween(200, easing = VelvetEaseOut)) { -it / 5 },
                modifier = Modifier
                    .fillMaxWidth()
                    .align(Alignment.TopCenter),
            ) {
                Box(
                    modifier = Modifier
                        .fillMaxWidth()
                        .height(112.dp)
                        .background(
                            Brush.verticalGradient(
                                0.0f to VelvetPureBlack.copy(alpha = 0.80f),
                                0.65f to VelvetPureBlack.copy(alpha = 0.34f),
                                1.0f to Color.Transparent,
                            ),
                        ),
                ) {
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(horizontal = 36.dp, vertical = 20.dp),
                        verticalAlignment = Alignment.Top,
                        horizontalArrangement = Arrangement.SpaceBetween,
                    ) {
                        Column(modifier = Modifier.weight(1f)) {
                            Text(
                                text = title,
                                color = VelvetFg,
                                fontSize = 18.sp,
                                fontWeight = FontWeight.SemiBold,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                            val epHeader = activeEpisodeSubtitle?.takeIf { it.isNotBlank() }
                            if (epHeader != null) {
                                Spacer(Modifier.height(2.dp))
                                Text(
                                    text = epHeader,
                                    color = VelvetMuted,
                                    fontSize = 12.sp,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                )
                            }
                        }

                        Spacer(Modifier.width(16.dp))

                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                        ) {
                            if (!isPlaying && !isBuffering && playbackError == null) {
                                Box(
                                    modifier = Modifier
                                        .clip(RoundedCornerShape(PillRadius))
                                        .background(VelvetSecondaryFill)
                                        .padding(horizontal = 11.dp, vertical = 4.dp),
                                ) {
                                    Text(
                                        text = "Paused",
                                        color = VelvetFg,
                                        fontSize = 11.sp,
                                        fontWeight = FontWeight.Medium,
                                        maxLines = 1,
                                    )
                                }
                            }
                            if (formatTagText.isNotBlank()) {
                                Box(
                                    modifier = Modifier
                                        .clip(RoundedCornerShape(PillRadius))
                                        .background(VelvetGlassSubtle)
                                        .padding(horizontal = 11.dp, vertical = 4.dp),
                                ) {
                                    Text(
                                        text = formatTagText,
                                        color = VelvetMuted,
                                        fontSize = 11.sp,
                                        fontWeight = FontWeight.Medium,
                                        maxLines = 1,
                                    )
                                }
                            }
                        }
                    }
                }
            }

            // Bottom feathered gradient + 4dp scrub bar w/ live preview timestamp + clean single control row
            AnimatedVisibility(
                visible = showOverlay || popoverOpen,
                enter = fadeIn(tween(160, easing = VelvetEaseOut)) +
                    slideInVertically(tween(180, easing = VelvetEaseOut)) { it / 5 },
                exit = fadeOut(tween(200, easing = VelvetEaseOut)) +
                    slideOutVertically(tween(200, easing = VelvetEaseOut)) { it / 5 },
                modifier = Modifier
                    .fillMaxWidth()
                    .align(Alignment.BottomCenter),
            ) {
                Box(
                    modifier = Modifier
                        .fillMaxWidth()
                        .height(186.dp)
                        .background(
                            Brush.verticalGradient(
                                0.0f to Color.Transparent,
                                0.38f to VelvetPureBlack.copy(alpha = 0.45f),
                                1.0f to VelvetPureBlack.copy(alpha = 0.90f),
                            ),
                        ),
                ) {
                    Column(
                        modifier = Modifier
                            .fillMaxWidth()
                            .align(Alignment.BottomCenter)
                            .padding(horizontal = 36.dp, vertical = 22.dp),
                    ) {
                        val effectivePosMs = if (isScrubbing && scrubPreviewMs > 0L) scrubPreviewMs else positionMs
                        val progress = if (durationMs > 0L) {
                            (effectivePosMs.toFloat() / durationMs.toFloat()).coerceIn(0f, 1f)
                        } else 0f
                        val buffered = if (durationMs > 0L) {
                            (bufferedMs.toFloat() / durationMs.toFloat()).coerceIn(progress, 1f)
                        } else 0f
                        val remainingMs = (durationMs - effectivePosMs).coerceAtLeast(0L)

                        // Live seek preview timestamp floating above scrub bar + elapsed/remaining row
                        BoxWithConstraints(
                            modifier = Modifier
                                .fillMaxWidth()
                                .height(22.dp),
                        ) {
                            val barWidth = maxWidth
                            val showPreview = isScrubbing || scrubFocused
                            val badgeWidth = 72.dp
                            val rawX = (barWidth * progress) - (badgeWidth / 2)
                            val clampedX = rawX.coerceIn(0.dp, (barWidth - badgeWidth).coerceAtLeast(0.dp))
                            val hideLeftElapsed = showPreview && clampedX < 84.dp
                            val hideRightRemaining = showPreview && (clampedX + badgeWidth) > (barWidth - 92.dp)

                            Row(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .align(Alignment.BottomCenter),
                                horizontalArrangement = Arrangement.SpaceBetween,
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                Text(
                                    text = formatDuration(effectivePosMs),
                                    color = if (hideLeftElapsed) Color.Transparent else VelvetFg,
                                    fontSize = 12.sp,
                                    fontWeight = FontWeight.Medium,
                                )
                                Text(
                                    text = if (durationMs > 0L) "-${formatDuration(remainingMs)}" else "--:--",
                                    color = if (hideRightRemaining) Color.Transparent else VelvetMuted,
                                    fontSize = 12.sp,
                                    fontWeight = FontWeight.Medium,
                                )
                            }

                            if (showPreview) {
                                Box(
                                    modifier = Modifier
                                        .offset(x = clampedX)
                                        .width(badgeWidth)
                                        .clip(RoundedCornerShape(6.dp))
                                        .background(Color(0xD9101014))
                                        .padding(vertical = 2.dp),
                                    contentAlignment = Alignment.Center,
                                ) {
                                    Text(
                                        text = formatDuration(effectivePosMs),
                                        color = VelvetFg,
                                        fontSize = 11.sp,
                                        fontWeight = FontWeight.SemiBold,
                                        maxLines = 1,
                                    )
                                }
                            }
                        }

                        Spacer(Modifier.height(6.dp))

                        // Full-width clean 4dp scrub bar (#E50914 played, translucent buffered, white focus thumb)
                        val thumbSize by animateDpAsState(
                            targetValue = if (scrubFocused || isScrubbing) 14.dp else 0.dp,
                            animationSpec = tween(140, easing = VelvetEaseOut),
                            label = "scrubThumbSize",
                        )
                        val trackHeight by animateDpAsState(
                            targetValue = if (scrubFocused || isScrubbing) 5.dp else 4.dp,
                            animationSpec = tween(140, easing = VelvetEaseOut),
                            label = "scrubTrackHeight",
                        )
                        BoxWithConstraints(
                            modifier = Modifier
                                .fillMaxWidth()
                                .height(18.dp)
                                .focusRequester(scrubBarRequester)
                                .onFocusChanged { scrubFocused = it.isFocused }
                                .focusable(),
                            contentAlignment = Alignment.CenterStart,
                        ) {
                            val barWidth = maxWidth
                            Box(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .height(trackHeight)
                                    .clip(RoundedCornerShape(PillRadius))
                                    .background(Color(0x36FFFFFF)),
                            ) {
                                Box(
                                    modifier = Modifier
                                        .fillMaxWidth(buffered)
                                        .height(trackHeight)
                                        .clip(RoundedCornerShape(PillRadius))
                                        .background(Color(0x5EFFFFFF)),
                                )
                                Box(
                                    modifier = Modifier
                                        .fillMaxWidth(progress)
                                        .height(trackHeight)
                                        .clip(RoundedCornerShape(PillRadius))
                                        .background(VelvetRed),
                                )
                            }
                            if (thumbSize > 0.dp) {
                                val thumbX = ((barWidth * progress) - (thumbSize / 2))
                                    .coerceIn(0.dp, (barWidth - thumbSize).coerceAtLeast(0.dp))
                                Box(
                                    modifier = Modifier
                                        .offset(x = thumbX)
                                        .size(thumbSize)
                                        .clip(CircleShape)
                                        .background(VelvetFg),
                                )
                            }
                        }

                        Spacer(Modifier.height(12.dp))

                        // Single clean D-pad control row below scrub bar (9dp white focus highlights)
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.SpaceBetween,
                        ) {
                            // Left: Play/Pause + Next Episode (when available)
                            Row(
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(8.dp),
                            ) {
                                OsdIconControl(
                                    icon = if (isPlaying) VelvetIcons.Pause else VelvetIcons.Play,
                                    contentDescription = if (isPlaying) strings.playerPause else strings.playerPlay,
                                    onClick = ::togglePlayPause,
                                    modifier = Modifier.focusRequester(playPauseRequester),
                                )
                                nextEpisodeTarget?.let { nextEp ->
                                    OsdControlButton(
                                        icon = VelvetIcons.SkipNext,
                                        label = "${strings.playerNextEpisode} · ${nextEp.label}",
                                        active = false,
                                        onClick = ::playNextEpisode,
                                    )
                                }
                            }

                            // Right: CDN/P2P, Audio & Subtitles, Quality & Sources, Speed, Stream Info / Stats
                            Row(
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(10.dp),
                            ) {
                                OsdControlButton(
                                    icon = VelvetIcons.Sources,
                                    label = tierToggleLabel,
                                    active = manualSourceLocked,
                                    dimmed = oppositeTierCount == 0,
                                    onClick = ::switchToOppositeTier,
                                    modifier = Modifier.focusRequester(tierToggleRequester),
                                )
                                OsdControlButton(
                                    icon = VelvetIcons.Subtitles,
                                    label = "${strings.playerAudio} & ${strings.playerSubtitles}",
                                    active = activePopover == PlayerPopover.AudioSubtitles,
                                    onClick = { togglePopover(PlayerPopover.AudioSubtitles) },
                                    modifier = Modifier.focusRequester(audioSubsRequester),
                                )
                                OsdControlButton(
                                    icon = VelvetIcons.Quality,
                                    label = qualityLabel,
                                    active = activePopover == PlayerPopover.VideoQuality,
                                    onClick = { togglePopover(PlayerPopover.VideoQuality) },
                                    modifier = Modifier.focusRequester(qualityRequester),
                                )
                                OsdControlButton(
                                    icon = VelvetIcons.Speed,
                                    label = speedLabel,
                                    active = activePopover == PlayerPopover.Speed || abs(playbackSpeed - 1.0f) > 0.01f,
                                    onClick = { togglePopover(PlayerPopover.Speed) },
                                    modifier = Modifier.focusRequester(speedRequester),
                                )
                                OsdControlButton(
                                    icon = VelvetIcons.Info,
                                    label = strings.playerStats,
                                    active = activePopover == PlayerPopover.Stats,
                                    onClick = { togglePopover(PlayerPopover.Stats) },
                                    modifier = Modifier.focusRequester(statsRequester),
                                )
                            }
                        }
                    }
                }
            }
        }

        // Trigger-anchored frosted popovers (rendered outside focus-blocked background tree)
        AnimatedVisibility(
            visible = !isExiting && activePopover == PlayerPopover.AudioSubtitles,
            enter = fadeIn(tween(150, easing = VelvetEaseOut)) +
                slideInVertically(tween(160, easing = VelvetEaseOut)) { it / 14 },
            exit = fadeOut(tween(120, easing = VelvetEaseOut)) +
                slideOutVertically(tween(120, easing = VelvetEaseOut)) { it / 14 },
            modifier = Modifier
                .align(Alignment.BottomEnd)
                .padding(bottom = 124.dp, end = 128.dp),
        ) {
            AudioSubtitlesPopover(
                audioTracks = displayAudioTracks,
                subtitleTracks = displaySubtitleTracks,
                variants = subtitleVariants,
                subtitleOffsetSec = subtitleOffsetSec,
                audioOffsetSec = audioOffsetSec,
                subtitleFontSize = subtitleFontSize,
                subtitleColorHex = subtitleColorHex,
                subtitleEdgeStyle = subtitleEdgeStyle,
                subtitleBgOpacity = subtitleBgOpacity,
                onSelectAudio = ::selectAudioTrack,
                onSelectSubtitle = ::selectSubtitleTrack,
                onSelectVariant = { variant ->
                    selectedVariantId = variant.id
                    val ext = externalSubtitles.firstOrNull { it.id == variant.id }
                    if (ext != null) {
                        selectExternalSubtitle(ext)
                    } else {
                        bumpOverlay()
                    }
                },
                subtitleTrailingLabels = subtitleTrailingLabels,
                onAdjustSubtitleOffset = { delta ->
                    val next = (subtitleOffsetSec + delta).coerceIn(-5f, 5f)
                    subtitleOffsetSec = next
                    persistSettings { it.copy(subtitleOffsetMs = (next * 1000f).toInt()) }
                    bumpOverlay()
                },
                onAdjustAudioOffset = { delta ->
                    audioOffsetSec = (audioOffsetSec + delta).coerceIn(-5f, 5f)
                    bumpOverlay()
                },
                onChangeSubtitleFontSize = { nextSize ->
                    subtitleFontSize = nextSize.coerceIn(18, 36)
                    persistSettings { it.copy(subtitleFontSize = subtitleFontSize) }
                    bumpOverlay()
                },
                onChangeSubtitleColor = { nextColor ->
                    subtitleColorHex = nextColor
                    persistSettings { it.copy(subColor = nextColor) }
                    bumpOverlay()
                },
                onChangeSubtitleEdgeStyle = { nextEdge ->
                    subtitleEdgeStyle = nextEdge
                    persistSettings { it.copy(subEdgeStyle = nextEdge) }
                    bumpOverlay()
                },
                onChangeSubtitleBgOpacity = { nextBg ->
                    subtitleBgOpacity = nextBg
                    persistSettings { it.copy(subBgOpacity = nextBg) }
                    bumpOverlay()
                },
                onDismiss = ::closePopover,
            )
        }

        AnimatedVisibility(
            visible = !isExiting && activePopover == PlayerPopover.VideoQuality,
            enter = fadeIn(tween(150, easing = VelvetEaseOut)) +
                slideInVertically(tween(160, easing = VelvetEaseOut)) { it / 14 },
            exit = fadeOut(tween(120, easing = VelvetEaseOut)) +
                slideOutVertically(tween(120, easing = VelvetEaseOut)) { it / 14 },
            modifier = Modifier
                .align(Alignment.BottomEnd)
                .padding(bottom = 124.dp, end = 88.dp),
        ) {
            VideoQualityPopover(
                options = DefaultQualityOptions,
                selectedKey = selectedQualityKey,
                activeStreamBadge = formatTagText,
                sourceCount = dynamicAvailableSources.size,
                onSelectQuality = ::applyQualityCap,
                onOpenSourceChooser = if (onOpenSourceChooser != null) {
                    {
                        activePopover = PlayerPopover.None
                        awaitingSourceChooserPick = true
                        onOpenSourceChooser()
                    }
                } else {
                    null
                },
                onDismiss = ::closePopover,
            )
        }

        AnimatedVisibility(
            visible = !isExiting && activePopover == PlayerPopover.Speed,
            enter = fadeIn(tween(150, easing = VelvetEaseOut)) +
                slideInVertically(tween(160, easing = VelvetEaseOut)) { it / 14 },
            exit = fadeOut(tween(120, easing = VelvetEaseOut)) +
                slideOutVertically(tween(120, easing = VelvetEaseOut)) { it / 14 },
            modifier = Modifier
                .align(Alignment.BottomEnd)
                .padding(bottom = 124.dp, end = 64.dp),
        ) {
            PlaybackSpeedPopover(
                currentSpeed = playbackSpeed,
                onSelectSpeed = { speed ->
                    playbackSpeed = speed
                    exoPlayer.setPlaybackSpeed(speed)
                    closePopover()
                },
                onDismiss = ::closePopover,
            )
        }

        AnimatedVisibility(
            visible = !isExiting && activePopover == PlayerPopover.Stats,
            enter = fadeIn(tween(150, easing = VelvetEaseOut)) +
                slideInVertically(tween(160, easing = VelvetEaseOut)) { it / 14 },
            exit = fadeOut(tween(120, easing = VelvetEaseOut)) +
                slideOutVertically(tween(120, easing = VelvetEaseOut)) { it / 14 },
            modifier = Modifier
                .align(Alignment.BottomEnd)
                .padding(bottom = 124.dp, end = 36.dp),
        ) {
            StreamStatsPopover(
                stats = streamStatsSnapshot,
                onDismiss = ::closePopover,
            )
        }
    }
}

private fun isLoopbackStreamUrl(url: String): Boolean {
    val lower = url.lowercase(Locale.US)
    return lower.startsWith("http://127.0.0.1") ||
        lower.startsWith("http://localhost") ||
        lower.startsWith("http://[::1]")
}

@OptIn(UnstableApi::class)
private fun buildMediaSource(
    url: String,
    headers: Map<String, String>,
    fileNameHint: String,
    forceHls: Boolean,
    isLocalP2p: Boolean,
): MediaSource {
    val ua = headers.entries.firstOrNull { it.key.equals("User-Agent", ignoreCase = true) }?.value
        ?: DEFAULT_PLAYER_USER_AGENT
    val filteredHeaders = headers.filterKeys { !it.equals("User-Agent", ignoreCase = true) }

    val httpFactory = DefaultHttpDataSource.Factory()
        .setAllowCrossProtocolRedirects(true)
        .setConnectTimeoutMs(if (isLocalP2p) 15_000 else 20_000)
        .setReadTimeoutMs(30_000)
        .setUserAgent(ua)
        .apply {
            if (filteredHeaders.isNotEmpty()) {
                setDefaultRequestProperties(filteredHeaders)
            }
        }

    val cleanPath = url.substringBefore('?').substringBefore('#').lowercase(Locale.US)
    val cleanHint = fileNameHint.lowercase(Locale.US)
    val mimeType = when {
        forceHls || cleanPath.endsWith(".m3u8") || url.contains(".m3u8", ignoreCase = true) ->
            MimeTypes.APPLICATION_M3U8
        cleanPath.endsWith(".mkv") || cleanHint.endsWith(".mkv") ->
            MimeTypes.VIDEO_MATROSKA
        cleanPath.endsWith(".mp4") || cleanPath.endsWith(".m4v") ||
            cleanHint.endsWith(".mp4") || cleanHint.endsWith(".m4v") ->
            MimeTypes.VIDEO_MP4
        cleanPath.endsWith(".webm") || cleanHint.endsWith(".webm") ->
            MimeTypes.VIDEO_WEBM
        else -> null
    }

    val mediaItem = ExoMediaItem.Builder()
        .setUri(url)
        .apply {
            if (mimeType != null) setMimeType(mimeType)
        }
        .build()

    val extractorsFactory = DefaultExtractorsFactory()
        .setConstantBitrateSeekingEnabled(true)

    return when {
        mimeType == MimeTypes.APPLICATION_M3U8 ->
            HlsMediaSource.Factory(httpFactory).createMediaSource(mediaItem)
        isLocalP2p || mimeType == MimeTypes.VIDEO_MATROSKA ||
            mimeType == MimeTypes.VIDEO_MP4 || mimeType == MimeTypes.VIDEO_WEBM ->
            ProgressiveMediaSource.Factory(httpFactory, extractorsFactory).createMediaSource(mediaItem)
        else ->
            DefaultMediaSourceFactory(httpFactory, extractorsFactory).createMediaSource(mediaItem)
    }
}

@OptIn(UnstableApi::class)
private fun applySubtitleStylingToView(
    subView: SubtitleView,
    fontSizeSp: Int,
    colorHex: String,
    fontStyle: String,
    edgeStyle: String,
    bgOpacityPct: Int,
    outlineSize: Int,
    verticalMarginPx: Int,
) {
    subView.setApplyEmbeddedStyles(false)
    subView.setApplyEmbeddedFontSizes(false)
    val fgColor = runCatching { android.graphics.Color.parseColor(colorHex) }
        .getOrDefault(android.graphics.Color.WHITE)
    val bgAlpha = ((bgOpacityPct.coerceIn(0, 100) / 100f) * 255f).toInt()
    val bgColor = if (bgAlpha > 0) {
        android.graphics.Color.argb(bgAlpha, 0, 0, 0)
    } else {
        android.graphics.Color.TRANSPARENT
    }
    val clampedOutline = outlineSize.coerceIn(0, 5)
    val edgeType = when (edgeStyle.lowercase(Locale.US)) {
        "none" -> CaptionStyleCompat.EDGE_TYPE_NONE
        "outline" -> if (clampedOutline == 0) CaptionStyleCompat.EDGE_TYPE_NONE else CaptionStyleCompat.EDGE_TYPE_OUTLINE
        "raised" -> CaptionStyleCompat.EDGE_TYPE_RAISED
        "depressed" -> CaptionStyleCompat.EDGE_TYPE_DEPRESSED
        else -> CaptionStyleCompat.EDGE_TYPE_DROP_SHADOW
    }
    val edgeAlpha = (100 + clampedOutline * 31).coerceIn(0, 255)
    val typeface = when (fontStyle.lowercase(Locale.US)) {
        "serif" -> Typeface.SERIF
        "mono" -> Typeface.MONOSPACE
        "bold_sans" -> Typeface.create(Typeface.SANS_SERIF, Typeface.BOLD)
        "rounded" -> if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            Typeface.create("sans-serif-rounded", Typeface.NORMAL)
        } else {
            Typeface.create("sans-serif-medium", Typeface.NORMAL)
        }
        else -> Typeface.SANS_SERIF
    }
    subView.setStyle(
        CaptionStyleCompat(
            fgColor,
            bgColor,
            android.graphics.Color.TRANSPARENT,
            edgeType,
            android.graphics.Color.argb(edgeAlpha, 0, 0, 0),
            typeface,
        ),
    )
    subView.setFixedTextSize(TypedValue.COMPLEX_UNIT_SP, fontSizeSp.coerceIn(18, 36).toFloat())
    val bottomFraction = (verticalMarginPx.coerceIn(8, 120) / 720f).coerceIn(0.03f, 0.22f)
    subView.setBottomPaddingFraction(bottomFraction)
}

@OptIn(UnstableApi::class)
private fun transformCuesForAlignment(cues: List<Cue>, alignment: String): List<Cue> {
    if (cues.isEmpty()) return cues
    val norm = alignment.lowercase(Locale.US)
    if (norm == "center") return cues
    return cues.map { cue ->
        val builder = cue.buildUpon()
        when (norm) {
            "left" -> builder
                .setTextAlignment(Layout.Alignment.ALIGN_NORMAL)
                .setPosition(0.05f)
                .setPositionAnchor(Cue.ANCHOR_TYPE_START)
            "right" -> builder
                .setTextAlignment(Layout.Alignment.ALIGN_OPPOSITE)
                .setPosition(0.95f)
                .setPositionAnchor(Cue.ANCHOR_TYPE_END)
        }
        builder.build()
    }
}

@OptIn(UnstableApi::class)
private fun applyQualityToBuilder(
    builder: DefaultTrackSelector.Parameters.Builder,
    qualityKey: String,
    autoCapToScreen: Boolean = true,
    screenMaxWidth: Int = 3840,
    screenMaxHeight: Int = 2160,
): DefaultTrackSelector.Parameters.Builder = when (qualityKey) {
    "4k" -> builder.setMaxVideoSize(3840, 2160).setForceHighestSupportedBitrate(true)
    "1440p" -> builder.setMaxVideoSize(2560, 1440).setForceHighestSupportedBitrate(true)
    "1080p" -> builder.setMaxVideoSize(1920, 1080).setForceHighestSupportedBitrate(true)
    "720p" -> builder.setMaxVideoSize(1280, 720).setForceHighestSupportedBitrate(true)
    else -> {
        val capW = if (autoCapToScreen) screenMaxWidth.coerceIn(1280, 3840) else 3840
        val capH = if (autoCapToScreen) screenMaxHeight.coerceIn(720, 2160) else 2160
        builder.clearVideoSizeConstraints()
            .setMaxVideoSize(capW, capH)
            .setForceHighestSupportedBitrate(false)
    }
}

@OptIn(UnstableApi::class)
private fun applyTrackPreferencesToBuilder(
    builder: DefaultTrackSelector.Parameters.Builder,
    preferredAudioLang: String,
    preferredSubLang: String,
    audioPassthrough: Boolean,
    applyAudioLang: Boolean,
    applySubLang: Boolean,
): DefaultTrackSelector.Parameters.Builder {
    if (applyAudioLang) {
        if (preferredAudioLang.isNotBlank() && preferredAudioLang != "original") {
            builder.setPreferredAudioLanguage(preferredAudioLang)
        } else {
            builder.setPreferredAudioLanguage(null)
        }
    }
    if (applySubLang) {
        if (preferredSubLang == "off") {
            builder.setTrackTypeDisabled(C.TRACK_TYPE_TEXT, true)
                .clearOverridesOfType(C.TRACK_TYPE_TEXT)
        } else if (preferredSubLang.isNotBlank()) {
            builder.setTrackTypeDisabled(C.TRACK_TYPE_TEXT, false)
                .setPreferredTextLanguage(preferredSubLang)
        }
    }
    if (audioPassthrough) {
        builder.setPreferredAudioMimeTypes(
            MimeTypes.AUDIO_E_AC3_JOC,
            MimeTypes.AUDIO_E_AC3,
            MimeTypes.AUDIO_AC3,
            MimeTypes.AUDIO_TRUEHD,
            MimeTypes.AUDIO_DTS_HD,
            MimeTypes.AUDIO_DTS,
        )
    } else {
        builder.setPreferredAudioMimeTypes()
    }
    return builder
}

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
private fun OsdIconControl(
    icon: ImageVector,
    contentDescription: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    active: Boolean = false,
) {
    val interactionSource = remember { MutableInteractionSource() }
    val focused by interactionSource.collectIsFocusedAsState()
    val scale by animateFloatAsState(
        targetValue = if (focused) 1.10f else 1.0f,
        animationSpec = VelvetFocusFloatSpring,
        label = "osdIconScale",
    )
    val bgColor by animateColorAsState(
        targetValue = if (focused) Color(0x20FFFFFF) else Color.Transparent,
        animationSpec = tween(VelvetFocusDurationMs, easing = VelvetEaseOut),
        label = "osdIconBg",
    )
    val iconTint by animateColorAsState(
        targetValue = if (focused || active) VelvetFg else VelvetFg.copy(alpha = 0.72f),
        animationSpec = tween(VelvetFocusDurationMs, easing = VelvetEaseOut),
        label = "osdIconTint",
    )

    Box(
        modifier = modifier
            .size(38.dp)
            .graphicsLayer {
                scaleX = scale
                scaleY = scale
            }
            .clip(RoundedCornerShape(FocusCornerRadius))
            .background(bgColor)
            .clickable(interactionSource = interactionSource, indication = null, onClick = onClick),
        contentAlignment = Alignment.Center,
    ) {
        Image(
            imageVector = icon,
            contentDescription = null,
            modifier = Modifier
                .size(20.dp)
                .offset(x = 0.dp, y = 1.dp),
            colorFilter = ColorFilter.tint(Color(0x8A000000)),
        )
        Image(
            imageVector = icon,
            contentDescription = contentDescription,
            modifier = Modifier.size(20.dp),
            colorFilter = ColorFilter.tint(iconTint),
        )
    }
}

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
private fun OsdControlButton(
    label: String,
    active: Boolean,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    icon: ImageVector? = null,
    dimmed: Boolean = false,
) {
    val interactionSource = remember { MutableInteractionSource() }
    val focused by interactionSource.collectIsFocusedAsState()
    val scale by animateFloatAsState(
        targetValue = if (focused) 1.08f else 1.0f,
        animationSpec = VelvetFocusFloatSpring,
        label = "osdControlScale",
    )
    val bgColor by animateColorAsState(
        targetValue = if (focused) Color(0x20FFFFFF) else Color.Transparent,
        animationSpec = tween(VelvetFocusDurationMs, easing = VelvetEaseOut),
        label = "osdControlBg",
    )
    val contentTint by animateColorAsState(
        targetValue = when {
            dimmed && focused -> VelvetFg.copy(alpha = 0.68f)
            dimmed -> VelvetFg.copy(alpha = 0.38f)
            focused || active -> VelvetFg
            else -> VelvetFg.copy(alpha = 0.72f)
        },
        animationSpec = tween(VelvetFocusDurationMs, easing = VelvetEaseOut),
        label = "osdControlTint",
    )

    Row(
        modifier = modifier
            .height(34.dp)
            .graphicsLayer {
                scaleX = scale
                scaleY = scale
            }
            .clip(RoundedCornerShape(FocusCornerRadius))
            .background(bgColor)
            .clickable(interactionSource = interactionSource, indication = null, onClick = onClick)
            .padding(horizontal = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(5.dp),
    ) {
        if (icon != null) {
            Box(contentAlignment = Alignment.Center) {
                Image(
                    imageVector = icon,
                    contentDescription = null,
                    modifier = Modifier
                        .size(15.dp)
                        .offset(y = 1.dp),
                    colorFilter = ColorFilter.tint(Color(0x8A000000)),
                )
                Image(
                    imageVector = icon,
                    contentDescription = null,
                    modifier = Modifier.size(15.dp),
                    colorFilter = ColorFilter.tint(contentTint),
                )
            }
        }
        Text(
            text = label,
            style = TextStyle(
                color = contentTint,
                fontSize = 12.sp,
                fontWeight = if (active || focused) FontWeight.SemiBold else FontWeight.Medium,
                shadow = OsdTextShadow,
            ),
            maxLines = 1,
        )
    }
}

private data class ParsedTracks(
    val audioOptions: List<AudioTrackOption>,
    val subtitleOptions: List<SubtitleTrackOption>,
    val audioRefs: Map<String, TrackGroupRef>,
    val subtitleRefs: Map<String, TrackGroupRef>,
    val activeVideoCodec: String?,
    val activeAudioCodec: String?,
    val activeFrameRate: Float,
)

private val TrailingEpisodeTagRegex = Regex("\\s*[•·\\-]\\s*S\\d+E\\d+.*$", RegexOption.IGNORE_CASE)

private fun cleanLookupTitle(raw: String): String =
    raw.replace(TrailingEpisodeTagRegex, "").trim().ifBlank { raw }

private fun isDeterministicExtractorFailure(error: Throwable): Boolean {
    var cur: Throwable? = error
    var depth = 0
    while (cur != null && depth < 8) {
        val isBadType = cur is IndexOutOfBoundsException ||
            cur is IllegalStateException ||
            cur is IllegalArgumentException
        val inExtractor = cur.stackTrace.any { frame ->
            frame.className.startsWith("androidx.media3.extractor.") ||
                frame.className.contains("HevcConfig", ignoreCase = true) ||
                frame.className.contains("AvcConfig", ignoreCase = true) ||
                frame.className.contains("MatroskaExtractor", ignoreCase = true)
        }
        val msgIndicatesParse = cur.message?.contains("HevcConfig", ignoreCase = true) == true ||
            cur.message?.contains("parseImpl", ignoreCase = true) == true
        if (isBadType && (inExtractor || msgIndicatesParse)) return true
        cur = cur.cause
        depth += 1
    }
    return false
}

@OptIn(UnstableApi::class)
private fun buildExternalSubtitleMediaSource(
    path: String,
    mimeType: String,
    langCode: String,
    label: String,
): MediaSource {
    val subConfig = ExoMediaItem.SubtitleConfiguration.Builder(Uri.fromFile(File(path)))
        .setMimeType(mimeType)
        .setLanguage(langCode.ifBlank { "und" })
        .setLabel(label)
        .setSelectionFlags(C.SELECTION_FLAG_DEFAULT or C.SELECTION_FLAG_AUTOSELECT)
        .build()
    return SingleSampleMediaSource.Factory(FileDataSource.Factory())
        .createMediaSource(subConfig, C.TIME_UNSET)
}

private fun subtitleMimeType(format: String?, path: String): String {
    val f = format?.lowercase(Locale.US).orEmpty()
    val p = path.lowercase(Locale.US)
    return when {
        f == "vtt" || f == "webvtt" || p.endsWith(".vtt") -> MimeTypes.TEXT_VTT
        f == "ass" || f == "ssa" || p.endsWith(".ass") || p.endsWith(".ssa") -> MimeTypes.TEXT_SSA
        else -> MimeTypes.APPLICATION_SUBRIP
    }
}

private fun normalizeSubLang(code: String): String = when (val c = code.trim().lowercase(Locale.US).substringBefore('-').substringBefore('_')) {
    "eng" -> "en"
    "ind" -> "id"
    "spa" -> "es"
    "fra", "fre" -> "fr"
    "jpn" -> "ja"
    "kor" -> "ko"
    "zho", "chi" -> "zh"
    "deu", "ger" -> "de"
    "por" -> "pt"
    "ita" -> "it"
    "rus" -> "ru"
    "ara" -> "ar"
    "hin" -> "hi"
    "tha" -> "th"
    "vie" -> "vi"
    "msa", "may" -> "ms"
    "nld", "dut" -> "nl"
    "pol" -> "pl"
    "tur" -> "tr"
    else -> c
}

private fun subLangMatches(code: String, preferred: String): Boolean {
    val normCode = normalizeSubLang(code)
    val normPref = normalizeSubLang(preferred)
    return normCode.isNotBlank() && normPref.isNotBlank() && normCode == normPref
}

private fun buildSubCacheKey(sub: ExternalSubtitleItem): String =
    "${sub.provider}_${sub.langCode}_${sub.id}_${sub.url.hashCode()}"

private fun shortProviderLabel(provider: String): String = when {
    provider.contains("opensubtitles", ignoreCase = true) -> "OS"
    provider.contains("gestdown", ignoreCase = true) -> "Gest"
    provider.contains("wyzie", ignoreCase = true) -> "Wyzie"
    else -> provider.take(8)
}

@OptIn(UnstableApi::class)
private fun extractTrackOptions(
    tracks: Tracks,
    source: StreamSource,
    ignoreTextLabel: String? = null,
): ParsedTracks {
    val audioOptions = mutableListOf<AudioTrackOption>()
    val subtitleOptions = mutableListOf<SubtitleTrackOption>()
    val audioRefs = mutableMapOf<String, TrackGroupRef>()
    val subtitleRefs = mutableMapOf<String, TrackGroupRef>()
    var anySubSelected = false
    var activeVideoCodec: String? = null
    var activeAudioCodec: String? = null
    var activeFrameRate = 0f

    tracks.groups.forEachIndexed { gIdx, group ->
        when (group.type) {
            C.TRACK_TYPE_VIDEO -> {
                for (tIdx in 0 until group.length) {
                    if (group.isTrackSelected(tIdx)) {
                        val fmt = group.getTrackFormat(tIdx)
                        activeVideoCodec = friendlyCodecLabel(fmt.sampleMimeType)
                        if (fmt.frameRate > 1f) activeFrameRate = fmt.frameRate
                    }
                }
            }
            C.TRACK_TYPE_AUDIO -> {
                for (tIdx in 0 until group.length) {
                    if (!group.isTrackSupported(tIdx)) continue
                    val fmt = group.getTrackFormat(tIdx)
                    val id = "a_${gIdx}_$tIdx"
                    val langCode = fmt.language.orEmpty()
                    val baseName = fmt.label?.takeIf { it.isNotBlank() }
                        ?: if (langCode.isNotBlank()) Locale(langCode).displayLanguage.replaceFirstChar { it.uppercase() }
                        else "Track ${audioOptions.size + 1}"
                    val channels = when (fmt.channelCount) {
                        1 -> "1.0"
                        2 -> "2.0"
                        6 -> "5.1"
                        8 -> "7.1"
                        else -> if (fmt.sampleMimeType == MimeTypes.AUDIO_E_AC3_JOC) "Atmos" else source.audio
                    }
                    val selected = group.isTrackSelected(tIdx)
                    if (selected) {
                        val codec = friendlyCodecLabel(fmt.sampleMimeType)
                        activeAudioCodec = listOfNotNull(codec, channels).joinToString(" ")
                    }
                    audioOptions += AudioTrackOption(
                        id = id,
                        label = baseName,
                        language = langCode,
                        channels = channels,
                        isSelected = selected,
                    )
                    audioRefs[id] = TrackGroupRef(id, group, tIdx)
                }
            }
            C.TRACK_TYPE_TEXT -> {
                for (tIdx in 0 until group.length) {
                    if (!group.isTrackSupported(tIdx)) continue
                    val fmt = group.getTrackFormat(tIdx)
                    val id = "s_${gIdx}_$tIdx"
                    val langCode = fmt.language.orEmpty()
                    val name = fmt.label?.takeIf { it.isNotBlank() }
                        ?: if (langCode.isNotBlank()) Locale(langCode).displayLanguage.replaceFirstChar { it.uppercase() }
                        else "Subtitle ${subtitleOptions.size + 1}"
                    if (ignoreTextLabel != null && name == ignoreTextLabel) continue
                    val selected = group.isTrackSelected(tIdx)
                    if (selected) anySubSelected = true
                    subtitleOptions += SubtitleTrackOption(
                        id = id,
                        label = name,
                        language = langCode,
                        isOff = false,
                        isSelected = selected,
                    )
                    subtitleRefs[id] = TrackGroupRef(id, group, tIdx)
                }
            }
        }
    }

    val finalSubtitles = listOf(
        SubtitleTrackOption(
            id = "sub_off",
            label = "Off",
            language = "",
            isOff = true,
            isSelected = !anySubSelected,
        ),
    ) + subtitleOptions

    return ParsedTracks(
        audioOptions = audioOptions,
        subtitleOptions = finalSubtitles,
        audioRefs = audioRefs,
        subtitleRefs = subtitleRefs,
        activeVideoCodec = activeVideoCodec,
        activeAudioCodec = activeAudioCodec,
        activeFrameRate = activeFrameRate,
    )
}

private fun friendlyCodecLabel(mime: String?): String? = when (mime) {
    MimeTypes.VIDEO_H265 -> "HEVC"
    MimeTypes.VIDEO_H264 -> "H.264"
    MimeTypes.VIDEO_AV1 -> "AV1"
    MimeTypes.VIDEO_VP9 -> "VP9"
    MimeTypes.VIDEO_DOLBY_VISION -> "Dolby Vision"
    MimeTypes.AUDIO_E_AC3_JOC -> "Atmos"
    MimeTypes.AUDIO_E_AC3 -> "DDP"
    MimeTypes.AUDIO_AC3 -> "DD"
    MimeTypes.AUDIO_AAC -> "AAC"
    MimeTypes.AUDIO_OPUS -> "Opus"
    MimeTypes.AUDIO_DTS, MimeTypes.AUDIO_DTS_HD -> "DTS"
    MimeTypes.AUDIO_TRUEHD -> "TrueHD"
    else -> null
}

@OptIn(UnstableApi::class)
private fun buildMediaCodecSelector(preferSoftwareVideo: Boolean): MediaCodecSelector =
    MediaCodecSelector { mimeType, requiresSecureDecoder, requiresTunnelingDecoder ->
        val defaults = MediaCodecSelector.DEFAULT.getDecoderInfos(
            mimeType,
            requiresSecureDecoder,
            requiresTunnelingDecoder,
        )
        if (!preferSoftwareVideo || !mimeType.startsWith("video/", ignoreCase = true)) {
            defaults
        } else {
            val isBuggyGoldfish: (ExoMediaCodecInfo) -> Boolean = { info ->
                val lower = info.name.lowercase(Locale.US)
                lower.startsWith("c2.goldfish.") || lower.startsWith("omx.goldfish.")
            }
            val isSoftwareDecoder: (ExoMediaCodecInfo) -> Boolean = { info ->
                val lower = info.name.lowercase(Locale.US)
                info.softwareOnly || lower.startsWith("c2.android.") || lower.startsWith("omx.google.")
            }
            val nonGoldfish = defaults.filterNot(isBuggyGoldfish)
            val candidates = if (nonGoldfish.isNotEmpty()) nonGoldfish else defaults
            val ordered = candidates.sortedByDescending { if (isSoftwareDecoder(it)) 1 else 0 }
            Log.i(
                TAG,
                "MediaCodecSelector mime=$mimeType preferSw=true ordered=${ordered.map { it.name }}",
            )
            ordered
        }
    }

private fun isEmulatorDevice(): Boolean =
    Build.FINGERPRINT.contains("generic", ignoreCase = true) ||
        Build.FINGERPRINT.contains("unknown", ignoreCase = true) ||
        Build.HARDWARE.contains("ranchu", ignoreCase = true) ||
        Build.HARDWARE.contains("goldfish", ignoreCase = true) ||
        Build.MODEL.contains("Emulator", ignoreCase = true) ||
        Build.MODEL.contains("Android SDK built for", ignoreCase = true) ||
        Build.PRODUCT.contains("sdk", ignoreCase = true)

private fun deviceSupportsSafeTunneling(): Boolean {
    if (isEmulatorDevice()) return false
    return runCatching {
        val list = MediaCodecList(MediaCodecList.ALL_CODECS)
        list.codecInfos.any { info ->
            if (info.isEncoder) return@any false
            val isHw = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                info.isHardwareAccelerated
            } else {
                !info.name.lowercase().startsWith("omx.google.") &&
                    !info.name.lowercase().startsWith("c2.android.")
            }
            if (!isHw) return@any false
            info.supportedTypes.any { mime ->
                (mime.equals(MimeTypes.VIDEO_DOLBY_VISION, ignoreCase = true) ||
                    mime.equals(MimeTypes.VIDEO_H265, ignoreCase = true)) &&
                    runCatching {
                        info.getCapabilitiesForType(mime)
                            .isFeatureSupported(MediaCodecInfo.CodecCapabilities.FEATURE_TunneledPlayback)
                    }.getOrDefault(false)
            }
        }
    }.getOrDefault(false)
}

private fun formatDuration(ms: Long): String {
    val totalSeconds = (ms / 1000L).coerceAtLeast(0L)
    val hours = totalSeconds / 3600L
    val minutes = (totalSeconds % 3600L) / 60L
    val seconds = totalSeconds % 60L
    return if (hours > 0L) {
        String.format(Locale.US, "%d:%02d:%02d", hours, minutes, seconds)
    } else {
        String.format(Locale.US, "%02d:%02d", minutes, seconds)
    }
}
