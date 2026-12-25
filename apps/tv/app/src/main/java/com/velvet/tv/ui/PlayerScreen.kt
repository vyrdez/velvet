package com.velvet.tv.ui

import android.media.MediaCodecInfo
import android.media.MediaCodecList
import android.os.Build
import android.view.LayoutInflater
import androidx.annotation.OptIn
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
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
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.platform.LocalContext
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
import androidx.media3.common.util.UnstableApi
import androidx.media3.datasource.DefaultHttpDataSource
import androidx.media3.exoplayer.DefaultRenderersFactory
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.exoplayer.hls.HlsMediaSource
import androidx.media3.exoplayer.source.DefaultMediaSourceFactory
import androidx.media3.exoplayer.source.MediaSource
import androidx.media3.exoplayer.source.ProgressiveMediaSource
import androidx.media3.exoplayer.trackselection.DefaultTrackSelector
import androidx.media3.extractor.DefaultExtractorsFactory
import androidx.media3.ui.PlayerView
import androidx.tv.material3.ExperimentalTvMaterial3Api
import androidx.tv.material3.Text
import com.velvet.tv.R
import com.velvet.tv.data.VelvetCoreBridge
import com.velvet.tv.model.ActiveStreamInfo
import com.velvet.tv.model.AudioTrackOption
import com.velvet.tv.model.StreamSource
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
import com.velvet.tv.theme.VelvetGlassSubtle
import com.velvet.tv.theme.VelvetMuted
import com.velvet.tv.theme.VelvetPureBlack
import com.velvet.tv.theme.VelvetRed
import com.velvet.tv.theme.VelvetSecondaryFill
import com.velvet.tv.ui.components.VelvetArcSpinner
import com.velvet.tv.ui.components.VelvetFrostedPopover
import com.velvet.tv.ui.components.VelvetIcons
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import java.util.Locale

private const val DEFAULT_PLAYER_USER_AGENT =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Chrome/131.0 Safari/537.36"
private const val MAX_PLAYBACK_ATTEMPTS = 4
private const val STUCK_BUFFER_TIMEOUT_MS = 18_000L
private const val OSD_AUTO_HIDE_MS = 4_000L

private val PlaybackSpeeds = listOf(1.0f, 1.25f, 1.5f, 2.0f, 0.75f)

private data class TrackGroupRef(
    val id: String,
    val group: Tracks.Group,
    val trackIndex: Int,
)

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
) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val effectiveSeekStepMs = (seekStepSecs.coerceIn(5, 60)) * 1_000L

    // Candidate queue: requested source first, then ranked backups (CDN/Native CDN first when preferred)
    val candidateQueue = remember(source, availableSources, preferCdnFirst) {
        val rankedBackups = rankSourcesForPlayback(availableSources, preferCdnFirst = preferCdnFirst)
        (listOf(source) + rankedBackups).distinctBy { candidate ->
            listOf(candidate.id, candidate.directUrl.orEmpty(), candidate.infoHash).joinToString("|")
        }
    }

    var attemptIndex by remember(source, initialStreamInfo.streamUrl) { mutableIntStateOf(0) }
    var activeSource by remember(source, initialStreamInfo.streamUrl) { mutableStateOf(source) }
    var activeStreamInfo by remember(source, initialStreamInfo.streamUrl) {
        val resolvedUrl = if (isDirectHttpSource(source)) {
            source.directUrl.orEmpty()
        } else {
            initialStreamInfo.streamUrl.ifBlank { source.directUrl.orEmpty() }
        }
        mutableStateOf(initialStreamInfo.copy(streamUrl = resolvedUrl))
    }
    var isSwitchingSource by remember { mutableStateOf(false) }
    var forceHlsFallback by remember { mutableStateOf(false) }
    var ownedFailoverHashes by remember { mutableStateOf(emptySet<String>()) }

    var isPlaying by remember { mutableStateOf(true) }
    var isBuffering by remember { mutableStateOf(true) }
    var playbackError by remember { mutableStateOf<String?>(null) }
    var positionMs by remember { mutableLongStateOf(initialPositionMs.coerceAtLeast(0L)) }
    var bufferedMs by remember { mutableLongStateOf(0L) }
    var durationMs by remember { mutableLongStateOf(0L) }
    var speedIdx by remember { mutableIntStateOf(0) }
    var hasRenderedFirstFrame by remember { mutableStateOf(false) }

    var showOverlay by remember { mutableStateOf(true) }
    var showInfoBar by remember { mutableStateOf(false) }
    var isScrubbing by remember { mutableStateOf(false) }
    var scrubFocused by remember { mutableStateOf(false) }
    var activePopover by remember { mutableStateOf(PlayerPopover.None) }
    var selectedQualityKey by remember { mutableStateOf(defaultQuality.lowercase().ifBlank { "auto" }) }
    var lastInteractionTick by remember { mutableLongStateOf(0L) }
    var lastScrubTick by remember { mutableLongStateOf(0L) }
    var liveStats by remember(activeStreamInfo.infoHash) { mutableStateOf(activeStreamInfo) }
    var rootHasFocus by remember { mutableStateOf(true) }

    var audioTrackOptions by remember { mutableStateOf<List<AudioTrackOption>>(emptyList()) }
    var subtitleTrackOptions by remember { mutableStateOf<List<SubtitleTrackOption>>(emptyList()) }
    var audioTrackRefs by remember { mutableStateOf<Map<String, TrackGroupRef>>(emptyMap()) }
    var subtitleTrackRefs by remember { mutableStateOf<Map<String, TrackGroupRef>>(emptyMap()) }
    var selectedVariantId by remember { mutableStateOf("default") }
    var subtitleOffsetSec by remember { mutableFloatStateOf(0f) }
    var audioOffsetSec by remember { mutableFloatStateOf(0f) }

    val tunnelingSupported = remember(allowTunneling) {
        allowTunneling && deviceSupportsSafeTunneling()
    }
    var useTunneling by remember(tunnelingSupported) { mutableStateOf(tunnelingSupported) }
    var attemptedTunnelFallback by remember(activeStreamInfo.streamUrl) { mutableStateOf(false) }

    val rootFocusRequester = remember { FocusRequester() }
    val playPauseRequester = remember { FocusRequester() }
    val audioSubsRequester = remember { FocusRequester() }
    val qualityRequester = remember { FocusRequester() }

    val trackSelector = remember {
        DefaultTrackSelector(context).apply {
            setParameters(
                applyQualityToBuilder(
                    builder = buildUponParameters().setTunnelingEnabled(useTunneling),
                    qualityKey = selectedQualityKey,
                ),
            )
        }
    }

    val exoPlayer = remember {
        val renderersFactory = DefaultRenderersFactory(context)
            .setExtensionRendererMode(DefaultRenderersFactory.EXTENSION_RENDERER_MODE_PREFER)
            .setEnableDecoderFallback(true)
            .setEnableAudioFloatOutput(false)

        val audioAttributes = AudioAttributes.Builder()
            .setUsage(C.USAGE_MEDIA)
            .setContentType(C.AUDIO_CONTENT_TYPE_MOVIE)
            .build()

        ExoPlayer.Builder(context, renderersFactory)
            .setTrackSelector(trackSelector)
            .setAudioAttributes(audioAttributes, true)
            .build()
    }

    fun tryFailover(reason: String) {
        val maxAttempts = minOf(MAX_PLAYBACK_ATTEMPTS, candidateQueue.size)
        val nextIdx = attemptIndex + 1
        if (nextIdx >= maxAttempts || isSwitchingSource) {
            if (!isSwitchingSource) {
                isBuffering = false
                playbackError = reason
            }
            return
        }
        val nextSource = candidateQueue[nextIdx]
        attemptIndex = nextIdx
        isSwitchingSource = true
        isBuffering = true
        playbackError = null
        forceHlsFallback = false
        hasRenderedFirstFrame = false

        scope.launch {
            val resolvedInfo = if (isDirectHttpSource(nextSource)) {
                ActiveStreamInfo(
                    infoHash = nextSource.infoHash,
                    fileIdx = nextSource.fileIdx ?: 0,
                    fileName = nextSource.filename ?: nextSource.title,
                    fileSize = nextSource.sizeBytes ?: 0L,
                    streamUrl = nextSource.directUrl.orEmpty(),
                    downloadedBytes = 0L,
                    downloadSpeedMbps = 0.0,
                    peersLive = 0,
                    progressPct = 0.0,
                    state = "direct",
                )
            } else {
                runCatching { bridge.startStream(nextSource) }.getOrNull()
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
                isSwitchingSource = false
            } else {
                isSwitchingSource = false
                tryFailover(reason)
            }
        }
    }

    // Load or swap MediaSource whenever active stream URL / headers / HLS fallback changes
    LaunchedEffect(activeStreamInfo.streamUrl, activeSource.id, forceHlsFallback) {
        val targetUrl = activeStreamInfo.streamUrl.ifBlank { activeSource.directUrl.orEmpty() }
        if (targetUrl.isBlank()) {
            tryFailover("Stream URL unavailable")
            return@LaunchedEffect
        }
        isBuffering = true
        playbackError = null
        val resumeMs = if (positionMs > 5_000L) positionMs else initialPositionMs
        val mediaSource = buildMediaSource(
            url = targetUrl,
            headers = activeSource.httpHeadersMap(),
            forceHls = forceHlsFallback,
        )
        exoPlayer.setMediaSource(mediaSource)
        if (resumeMs > 5_000L) {
            exoPlayer.seekTo(resumeMs)
        }
        exoPlayer.playWhenReady = true
        exoPlayer.prepare()
    }

    DisposableEffect(exoPlayer) {
        val listener = object : Player.Listener {
            override fun onRenderedFirstFrame() {
                hasRenderedFirstFrame = true
                isBuffering = false
            }

            override fun onIsPlayingChanged(playing: Boolean) {
                isPlaying = playing
                if (!playing && exoPlayer.duration > 0L) {
                    onProgressUpdate?.invoke(
                        exoPlayer.currentPosition.coerceAtLeast(0L),
                        exoPlayer.duration,
                    )
                }
            }

            override fun onPlaybackStateChanged(playbackState: Int) {
                isBuffering = playbackState == Player.STATE_BUFFERING
                if (playbackState == Player.STATE_READY) {
                    playbackError = null
                }
                if (exoPlayer.duration > 0L) {
                    durationMs = exoPlayer.duration
                }
            }

            override fun onTracksChanged(tracks: Tracks) {
                val parsed = extractTrackOptions(tracks, activeSource)
                audioTrackOptions = parsed.audioOptions
                subtitleTrackOptions = parsed.subtitleOptions
                audioTrackRefs = parsed.audioRefs
                subtitleTrackRefs = parsed.subtitleRefs
            }

            override fun onPlayerError(error: PlaybackException) {
                when {
                    useTunneling && !attemptedTunnelFallback -> {
                        attemptedTunnelFallback = true
                        useTunneling = false
                        trackSelector.setParameters(
                            trackSelector.buildUponParameters().setTunnelingEnabled(false),
                        )
                        exoPlayer.prepare()
                        exoPlayer.playWhenReady = true
                    }
                    !forceHlsFallback &&
                        error.errorCode == PlaybackException.ERROR_CODE_PARSING_CONTAINER_UNSUPPORTED &&
                        isDirectHttpSource(activeSource) -> {
                        forceHlsFallback = true
                    }
                    else -> {
                        tryFailover(error.localizedMessage ?: "Playback failed")
                    }
                }
            }
        }
        exoPlayer.addListener(listener)
        onDispose {
            val finalPos = exoPlayer.currentPosition.coerceAtLeast(0L)
            val finalDur = exoPlayer.duration.coerceAtLeast(durationMs)
            if (finalDur > 0L) {
                onProgressUpdate?.invoke(finalPos, finalDur)
            }
            exoPlayer.removeListener(listener)
            exoPlayer.release()
            val extraHashes = ownedFailoverHashes
            if (extraHashes.isNotEmpty()) {
                scope.launch {
                    extraHashes.forEach { hash -> runCatching { bridge.stopStream(hash) } }
                }
            }
        }
    }

    // Periodic playback position, progress sync & P2P stream telemetry polling
    LaunchedEffect(exoPlayer, activeStreamInfo.infoHash) {
        var tick = 0
        while (true) {
            positionMs = exoPlayer.currentPosition.coerceAtLeast(0L)
            bufferedMs = exoPlayer.bufferedPosition.coerceAtLeast(positionMs)
            if (exoPlayer.duration > 0L) durationMs = exoPlayer.duration
            val hash = activeStreamInfo.infoHash
            if (hash.isNotBlank() && !isDirectHttpSource(activeSource)) {
                bridge.getStreamStats(hash)?.let { liveStats = it }
            }
            if (tick % 5 == 0 && durationMs > 0L && exoPlayer.isPlaying) {
                onProgressUpdate?.invoke(positionMs, durationMs)
            }
            tick += 1
            delay(1_000L)
        }
    }

    // Auto-failover if stuck buffering at 0:00 with 0 bytes decoded for 18s
    LaunchedEffect(activeSource.id, activeStreamInfo.streamUrl, isBuffering, hasRenderedFirstFrame, isSwitchingSource) {
        if (isBuffering && !hasRenderedFirstFrame && !isSwitchingSource && playbackError == null) {
            delay(STUCK_BUFFER_TIMEOUT_MS)
            val stuckAtStart = exoPlayer.currentPosition <= 1_000L &&
                exoPlayer.bufferedPosition <= exoPlayer.currentPosition + 500L &&
                liveStats.downloadedBytes == 0L
            if (stuckAtStart && !hasRenderedFirstFrame) {
                tryFailover("Stream timed out")
            }
        }
    }

    // Clear transient scrub thumb emphasis
    LaunchedEffect(lastScrubTick) {
        if (lastScrubTick > 0L) {
            isScrubbing = true
            delay(1_200L)
            isScrubbing = false
        }
    }

    // Auto-hide OSD after 4s idle while playing and no popover open
    LaunchedEffect(showOverlay, isPlaying, activePopover, lastInteractionTick) {
        if (showOverlay && isPlaying && activePopover == PlayerPopover.None) {
            delay(OSD_AUTO_HIDE_MS)
            showOverlay = false
        }
    }

    LaunchedEffect(Unit) {
        runCatching { rootFocusRequester.requestFocus() }
    }

    fun bumpOverlay() {
        showOverlay = true
        lastInteractionTick += 1L
    }

    fun closePopover() {
        val prev = activePopover
        activePopover = PlayerPopover.None
        bumpOverlay()
        when (prev) {
            PlayerPopover.AudioSubtitles -> runCatching { audioSubsRequester.requestFocus() }
            PlayerPopover.VideoQuality -> runCatching { qualityRequester.requestFocus() }
            PlayerPopover.None -> runCatching { rootFocusRequester.requestFocus() }
        }
    }

    fun togglePlayPause() {
        if (exoPlayer.isPlaying) exoPlayer.pause() else exoPlayer.play()
        bumpOverlay()
    }

    fun seekBy(deltaMs: Long) {
        val target = (exoPlayer.currentPosition + deltaMs).coerceAtLeast(0L)
        val clamped = if (durationMs > 0L) target.coerceAtMost(durationMs) else target
        exoPlayer.seekTo(clamped)
        positionMs = clamped
        lastScrubTick += 1L
        bumpOverlay()
    }

    fun applyQualityCap(opt: QualityOption) {
        selectedQualityKey = opt.key
        trackSelector.setParameters(
            applyQualityToBuilder(trackSelector.buildUponParameters(), opt.key),
        )
        closePopover()
    }

    fun selectAudioTrack(option: AudioTrackOption) {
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

    fun selectSubtitleTrack(option: SubtitleTrackOption) {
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

    val tier = remember(activeSource) { classifySourceTier(activeSource) }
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
    val displaySubtitleTracks = remember(subtitleTrackOptions) {
        subtitleTrackOptions.ifEmpty {
            listOf(
                SubtitleTrackOption(
                    id = "sub_off",
                    label = "Off",
                    language = "",
                    isOff = true,
                    isSelected = true,
                ),
            )
        }
    }
    val subtitleVariants = remember(selectedVariantId) {
        listOf(
            SubtitleVariant(id = "default", label = "Default", isSelected = selectedVariantId == "default"),
            SubtitleVariant(id = "sdh", label = "SDH / Hearing Impaired", isSelected = selectedVariantId == "sdh"),
            SubtitleVariant(id = "forced", label = "Forced Only", isSelected = selectedVariantId == "forced"),
        )
    }

    val topSubtitle = remember(episodeSubtitle, activeSource) {
        episodeSubtitle?.takeIf { it.isNotBlank() }
            ?: listOfNotNull(activeSource.quality, activeSource.hdr, activeSource.codec, activeSource.audio)
                .joinToString(" · ")
    }

    val bufferingStatusText = remember(isSwitchingSource, activeSource, tier, liveStats.peersLive) {
        when {
            isSwitchingSource -> "Switching stream…"
            tier == SourceTier.P2P && liveStats.peersLive > 0 -> "${activeSource.quality} · ${liveStats.peersLive} peers"
            tier == SourceTier.P2P -> "Connecting…"
            else -> "${activeSource.quality} · ${tier.label}"
        }
    }

    val currentSpeed = PlaybackSpeeds[speedIdx]
    val speedLabel = if (currentSpeed == 1.0f) "1x" else "${currentSpeed}x"
    val qualityLabel = when (selectedQualityKey) {
        "4k" -> "4K"
        "1440p" -> "1440p"
        "1080p" -> "1080p"
        "720p" -> "720p"
        else -> activeSource.quality.ifBlank { "Auto" }
    }

    Box(
        modifier = Modifier
            .fillMaxSize()
            .background(VelvetPureBlack)
            .focusRequester(rootFocusRequester)
            .onFocusChanged { rootHasFocus = it.isFocused }
            .focusable()
            .onPreviewKeyEvent { event ->
                if (event.type != KeyEventType.KeyDown) return@onPreviewKeyEvent false

                when (event.key) {
                    Key.Back, Key.Escape -> {
                        if (activePopover != PlayerPopover.None) {
                            closePopover()
                        } else {
                            onExit()
                        }
                        true
                    }
                    Key.MediaPlayPause, Key.Spacebar -> {
                        togglePlayPause()
                        true
                    }
                    Key.MediaRewind -> {
                        seekBy(-effectiveSeekStepMs)
                        true
                    }
                    Key.MediaFastForward -> {
                        seekBy(effectiveSeekStepMs)
                        true
                    }
                    Key.DirectionCenter, Key.Enter -> {
                        if (activePopover == PlayerPopover.None && (!showOverlay || rootHasFocus)) {
                            togglePlayPause()
                            true
                        } else {
                            false
                        }
                    }
                    Key.DirectionLeft -> {
                        if (activePopover == PlayerPopover.None && (!showOverlay || rootHasFocus || scrubFocused)) {
                            seekBy(-effectiveSeekStepMs)
                            true
                        } else {
                            lastInteractionTick += 1L
                            false
                        }
                    }
                    Key.DirectionRight -> {
                        if (activePopover == PlayerPopover.None && (!showOverlay || rootHasFocus || scrubFocused)) {
                            seekBy(effectiveSeekStepMs)
                            true
                        } else {
                            lastInteractionTick += 1L
                            false
                        }
                    }
                    Key.DirectionUp, Key.DirectionDown -> {
                        if (!showOverlay) {
                            bumpOverlay()
                            runCatching { playPauseRequester.requestFocus() }
                            true
                        } else if (rootHasFocus && event.key == Key.DirectionDown && activePopover == PlayerPopover.None) {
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
        // Hardware SurfaceView for clean 1080p / 4K HDR10 / Dolby Vision output
        AndroidView(
            factory = { ctx ->
                (LayoutInflater.from(ctx).inflate(R.layout.view_exo_player, null) as PlayerView).apply {
                    player = exoPlayer
                    keepScreenOn = true
                }
            },
            update = { view ->
                if (view.player !== exoPlayer) {
                    view.player = exoPlayer
                }
            },
            onRelease = { view ->
                view.player = null
            },
            modifier = Modifier.fillMaxSize(),
        )

        // Minimal desktop-matching tapered white arc spinner centered over video
        AnimatedVisibility(
            visible = (isBuffering || isSwitchingSource) && playbackError == null,
            enter = fadeIn(tween(180, easing = VelvetEaseOut)),
            exit = fadeOut(tween(220, easing = VelvetEaseOut)),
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

        // Clean frosted monochrome error state when all attempts fail
        playbackError?.let { err ->
            VelvetFrostedPopover(
                blurDp = 24.dp,
                modifier = Modifier
                    .align(Alignment.Center)
                    .padding(horizontal = 32.dp),
            ) {
                Column(
                    modifier = Modifier.padding(horizontal = 28.dp, vertical = 22.dp),
                    horizontalAlignment = Alignment.CenterHorizontally,
                    verticalArrangement = Arrangement.spacedBy(12.dp),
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
                    Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                        OsdPillButton(
                            label = "Retry",
                            active = false,
                            onClick = {
                                playbackError = null
                                attemptIndex = 0
                                hasRenderedFirstFrame = false
                                forceHlsFallback = false
                                isBuffering = true
                                val retryUrl = if (isDirectHttpSource(activeSource)) {
                                    activeSource.directUrl.orEmpty()
                                } else {
                                    activeStreamInfo.streamUrl.ifBlank { activeSource.directUrl.orEmpty() }
                                }
                                if (retryUrl.isNotBlank()) {
                                    exoPlayer.setMediaSource(
                                        buildMediaSource(
                                            url = retryUrl,
                                            headers = activeSource.httpHeadersMap(),
                                            forceHls = false,
                                        ),
                                    )
                                    exoPlayer.prepare()
                                    exoPlayer.playWhenReady = true
                                } else {
                                    tryFailover("Stream URL unavailable")
                                }
                            },
                        )
                        if (onOpenSourceChooser != null) {
                            OsdPillButton(
                                label = "Sources",
                                active = false,
                                onClick = {
                                    playbackError = null
                                    onOpenSourceChooser()
                                },
                            )
                        }
                        OsdPillButton(
                            label = "Exit",
                            active = false,
                            onClick = onExit,
                        )
                    }
                }
            }
        }

        // Apple TV / Netflix style 10-foot transparent OSD fading over video
        AnimatedVisibility(
            visible = showOverlay || activePopover != PlayerPopover.None,
            enter = fadeIn(tween(160, easing = VelvetEaseOut)),
            exit = fadeOut(tween(220, easing = VelvetEaseOut)),
            modifier = Modifier.fillMaxSize(),
        ) {
            Box(modifier = Modifier.fillMaxSize()) {
                // Top edge fade
                Box(
                    modifier = Modifier
                        .fillMaxWidth()
                        .height(140.dp)
                        .align(Alignment.TopCenter)
                        .background(
                            Brush.verticalGradient(
                                0.0f to VelvetPureBlack.copy(alpha = 0.78f),
                                1.0f to Color.Transparent,
                            ),
                        ),
                )
                // Bottom edge fade
                Box(
                    modifier = Modifier
                        .fillMaxWidth()
                        .height(220.dp)
                        .align(Alignment.BottomCenter)
                        .background(
                            Brush.verticalGradient(
                                0.0f to Color.Transparent,
                                1.0f to VelvetPureBlack.copy(alpha = 0.88f),
                            ),
                        ),
                )

                // Top bar: Back + Bold Title + Muted Episode/Format subtitle
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .align(Alignment.TopCenter)
                        .padding(horizontal = 44.dp, vertical = 30.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween,
                ) {
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(16.dp),
                        modifier = Modifier.weight(1f),
                    ) {
                        OsdIconButton(
                            icon = VelvetIcons.ArrowLeft,
                            contentDescription = "Back",
                            onClick = {
                                if (activePopover != PlayerPopover.None) closePopover() else onExit()
                            },
                        )
                        Column {
                            Text(
                                text = title,
                                color = VelvetFg,
                                fontSize = 20.sp,
                                fontWeight = FontWeight.SemiBold,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                            if (topSubtitle.isNotBlank()) {
                                Spacer(Modifier.height(2.dp))
                                Text(
                                    text = topSubtitle,
                                    color = VelvetMuted,
                                    fontSize = 12.sp,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                )
                            }
                        }
                    }

                    if (!isPlaying && !isBuffering && playbackError == null) {
                        Box(
                            modifier = Modifier
                                .clip(RoundedCornerShape(PillRadius))
                                .background(VelvetSecondaryFill)
                                .padding(horizontal = 14.dp, vertical = 5.dp),
                        ) {
                            Text(
                                text = "Paused",
                                color = VelvetFg,
                                fontSize = 12.sp,
                                fontWeight = FontWeight.Medium,
                            )
                        }
                    }

                    Box(
                        modifier = Modifier.weight(1f),
                        contentAlignment = Alignment.CenterEnd,
                    ) {
                        if (showInfoBar) {
                            Box(
                                modifier = Modifier
                                    .clip(RoundedCornerShape(PillRadius))
                                    .background(VelvetSecondaryFill)
                                    .padding(horizontal = 12.dp, vertical = 5.dp),
                            ) {
                                val statsText = if (tier == SourceTier.P2P) {
                                    String.format(
                                        Locale.US,
                                        "%s · %d peers · %.1f Mbps",
                                        tier.label,
                                        liveStats.peersLive,
                                        liveStats.downloadSpeedMbps,
                                    )
                                } else {
                                    listOfNotNull(
                                        tier.label,
                                        activeSource.httpBackendName?.takeIf { it.isNotBlank() },
                                        activeSource.codec?.takeIf { it.isNotBlank() },
                                    ).joinToString(" · ")
                                }
                                Text(
                                    text = statsText,
                                    color = VelvetFg,
                                    fontSize = 11.sp,
                                    maxLines = 1,
                                )
                            }
                        }
                    }
                }

                // Trigger-anchored frosted popovers
                AnimatedVisibility(
                    visible = activePopover == PlayerPopover.AudioSubtitles,
                    enter = fadeIn(tween(160, easing = VelvetEaseOut)) +
                        slideInVertically(tween(160, easing = VelvetEaseOut)) { it / 12 },
                    exit = fadeOut(tween(120, easing = VelvetEaseOut)) +
                        slideOutVertically(tween(120, easing = VelvetEaseOut)) { it / 12 },
                    modifier = Modifier
                        .align(Alignment.BottomEnd)
                        .padding(bottom = 128.dp, end = 160.dp),
                ) {
                    AudioSubtitlesPopover(
                        audioTracks = displayAudioTracks,
                        subtitleTracks = displaySubtitleTracks,
                        variants = subtitleVariants,
                        subtitleOffsetSec = subtitleOffsetSec,
                        audioOffsetSec = audioOffsetSec,
                        onSelectAudio = ::selectAudioTrack,
                        onSelectSubtitle = ::selectSubtitleTrack,
                        onSelectVariant = { selectedVariantId = it.id; bumpOverlay() },
                        onAdjustSubtitleOffset = { delta ->
                            subtitleOffsetSec = (subtitleOffsetSec + delta).coerceIn(-5f, 5f)
                            bumpOverlay()
                        },
                        onAdjustAudioOffset = { delta ->
                            audioOffsetSec = (audioOffsetSec + delta).coerceIn(-5f, 5f)
                            bumpOverlay()
                        },
                    )
                }

                AnimatedVisibility(
                    visible = activePopover == PlayerPopover.VideoQuality,
                    enter = fadeIn(tween(160, easing = VelvetEaseOut)) +
                        slideInVertically(tween(160, easing = VelvetEaseOut)) { it / 12 },
                    exit = fadeOut(tween(120, easing = VelvetEaseOut)) +
                        slideOutVertically(tween(120, easing = VelvetEaseOut)) { it / 12 },
                    modifier = Modifier
                        .align(Alignment.BottomEnd)
                        .padding(bottom = 128.dp, end = 44.dp),
                ) {
                    VideoQualityPopover(
                        options = DefaultQualityOptions,
                        selectedKey = selectedQualityKey,
                        activeStreamBadge = activeSource.quality,
                        onSelectQuality = ::applyQualityCap,
                        onOpenSourceChooser = {
                            activePopover = PlayerPopover.None
                            onOpenSourceChooser?.invoke()
                        },
                    )
                }

                // Bottom scrub bar + generous 10-foot control strip
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .align(Alignment.BottomCenter)
                        .padding(horizontal = 44.dp, vertical = 28.dp),
                ) {
                    val progress = if (durationMs > 0L) {
                        (positionMs.toFloat() / durationMs.toFloat()).coerceIn(0f, 1f)
                    } else 0f
                    val buffered = if (durationMs > 0L) {
                        (bufferedMs.toFloat() / durationMs.toFloat()).coerceIn(progress, 1f)
                    } else 0f
                    val remainingMs = (durationMs - positionMs).coerceAtLeast(0L)

                    // Elapsed & remaining timestamps
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Text(
                            text = formatDuration(positionMs),
                            color = VelvetFg,
                            fontSize = 12.sp,
                            fontWeight = FontWeight.Medium,
                        )
                        Text(
                            text = if (durationMs > 0L) "-${formatDuration(remainingMs)}" else "--:--",
                            color = VelvetMuted,
                            fontSize = 12.sp,
                            fontWeight = FontWeight.Medium,
                        )
                    }

                    Spacer(Modifier.height(8.dp))

                    // Full-width sleek 4dp scrub bar (#E50914 played, translucent white buffered, white thumb)
                    val thumbSize by animateDpAsState(
                        targetValue = if (scrubFocused || isScrubbing) 14.dp else 0.dp,
                        animationSpec = tween(140, easing = VelvetEaseOut),
                        label = "scrubThumbSize",
                    )
                    BoxWithConstraints(
                        modifier = Modifier
                            .fillMaxWidth()
                            .height(18.dp)
                            .onFocusChanged { scrubFocused = it.isFocused }
                            .focusable(),
                        contentAlignment = Alignment.CenterStart,
                    ) {
                        val barWidth = maxWidth
                        Box(
                            modifier = Modifier
                                .fillMaxWidth()
                                .height(4.dp)
                                .clip(RoundedCornerShape(PillRadius))
                                .background(Color(0x33FFFFFF)),
                        ) {
                            Box(
                                modifier = Modifier
                                    .fillMaxWidth(buffered)
                                    .height(4.dp)
                                    .clip(RoundedCornerShape(PillRadius))
                                    .background(Color(0x59FFFFFF)),
                            )
                            Box(
                                modifier = Modifier
                                    .fillMaxWidth(progress)
                                    .height(4.dp)
                                    .clip(RoundedCornerShape(PillRadius))
                                    .background(VelvetRed),
                            )
                        }
                        if (thumbSize > 0.dp) {
                            Box(
                                modifier = Modifier
                                    .offset(x = (barWidth * progress) - (thumbSize / 2))
                                    .size(thumbSize)
                                    .clip(CircleShape)
                                    .background(VelvetFg),
                            )
                        }
                    }

                    Spacer(Modifier.height(12.dp))

                    // Clean balanced controls row
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.SpaceBetween,
                    ) {
                        // Left cluster: Play/Pause, Replay10, Forward10, subtle source pill
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(10.dp),
                        ) {
                            OsdIconButton(
                                icon = if (isPlaying) VelvetIcons.Pause else VelvetIcons.Play,
                                contentDescription = if (isPlaying) "Pause" else "Play",
                                onClick = ::togglePlayPause,
                                sizeDp = 40,
                                iconDp = 20,
                                modifier = Modifier.focusRequester(playPauseRequester),
                            )
                            OsdIconButton(
                                icon = VelvetIcons.Replay10,
                                contentDescription = "Rewind ${effectiveSeekStepMs / 1000} seconds",
                                onClick = { seekBy(-effectiveSeekStepMs) },
                            )
                            OsdIconButton(
                                icon = VelvetIcons.Forward10,
                                contentDescription = "Forward ${effectiveSeekStepMs / 1000} seconds",
                                onClick = { seekBy(effectiveSeekStepMs) },
                            )
                            Box(
                                modifier = Modifier
                                    .clip(RoundedCornerShape(PillRadius))
                                    .background(VelvetGlassSubtle)
                                    .padding(horizontal = 10.dp, vertical = 5.dp),
                            ) {
                                Text(
                                    text = tier.label,
                                    color = VelvetMuted,
                                    fontSize = 11.sp,
                                    fontWeight = FontWeight.Medium,
                                    maxLines = 1,
                                )
                            }
                        }

                        // Right cluster: Subtitles & Audio, Quality, Sources, Speed, Info
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                        ) {
                            OsdPillButton(
                                icon = VelvetIcons.Subtitles,
                                label = "Subtitles & Audio",
                                active = activePopover == PlayerPopover.AudioSubtitles,
                                onClick = {
                                    activePopover = if (activePopover == PlayerPopover.AudioSubtitles) {
                                        PlayerPopover.None
                                    } else {
                                        PlayerPopover.AudioSubtitles
                                    }
                                    bumpOverlay()
                                },
                                modifier = Modifier.focusRequester(audioSubsRequester),
                            )
                            OsdPillButton(
                                icon = VelvetIcons.Quality,
                                label = qualityLabel,
                                active = activePopover == PlayerPopover.VideoQuality,
                                onClick = {
                                    activePopover = if (activePopover == PlayerPopover.VideoQuality) {
                                        PlayerPopover.None
                                    } else {
                                        PlayerPopover.VideoQuality
                                    }
                                    bumpOverlay()
                                },
                                modifier = Modifier.focusRequester(qualityRequester),
                            )
                            if (onOpenSourceChooser != null || availableSources.isNotEmpty()) {
                                OsdIconButton(
                                    icon = VelvetIcons.Sources,
                                    contentDescription = "Sources",
                                    onClick = {
                                        activePopover = PlayerPopover.None
                                        onOpenSourceChooser?.invoke()
                                    },
                                )
                            }
                            OsdPillButton(
                                icon = VelvetIcons.Speed,
                                label = speedLabel,
                                active = currentSpeed != 1.0f,
                                onClick = {
                                    speedIdx = (speedIdx + 1) % PlaybackSpeeds.size
                                    exoPlayer.setPlaybackSpeed(PlaybackSpeeds[speedIdx])
                                    bumpOverlay()
                                },
                            )
                            OsdIconButton(
                                icon = VelvetIcons.Info,
                                contentDescription = "Stream info",
                                active = showInfoBar,
                                onClick = {
                                    showInfoBar = !showInfoBar
                                    bumpOverlay()
                                },
                            )
                        }
                    }
                }
            }
        }
    }
}

@OptIn(UnstableApi::class)
private fun buildMediaSource(
    url: String,
    headers: Map<String, String>,
    forceHls: Boolean,
): MediaSource {
    val ua = headers.entries.firstOrNull { it.key.equals("User-Agent", ignoreCase = true) }?.value
        ?: DEFAULT_PLAYER_USER_AGENT
    val filteredHeaders = headers.filterKeys { !it.equals("User-Agent", ignoreCase = true) }

    val httpFactory = DefaultHttpDataSource.Factory()
        .setAllowCrossProtocolRedirects(true)
        .setConnectTimeoutMs(20_000)
        .setReadTimeoutMs(30_000)
        .setUserAgent(ua)
        .apply {
            if (filteredHeaders.isNotEmpty()) {
                setDefaultRequestProperties(filteredHeaders)
            }
        }

    val cleanPath = url.substringBefore('?').substringBefore('#').lowercase()
    val mimeType = when {
        forceHls || cleanPath.endsWith(".m3u8") || url.contains(".m3u8", ignoreCase = true) -> MimeTypes.APPLICATION_M3U8
        cleanPath.endsWith(".mkv") -> MimeTypes.VIDEO_MATROSKA
        cleanPath.endsWith(".mp4") || cleanPath.endsWith(".m4v") -> MimeTypes.VIDEO_MP4
        cleanPath.endsWith(".webm") -> MimeTypes.VIDEO_WEBM
        else -> null
    }

    val mediaItem = ExoMediaItem.Builder()
        .setUri(url)
        .apply {
            if (mimeType != null) setMimeType(mimeType)
        }
        .build()

    val extractorsFactory = DefaultExtractorsFactory()
    return when (mimeType) {
        MimeTypes.APPLICATION_M3U8 -> HlsMediaSource.Factory(httpFactory).createMediaSource(mediaItem)
        MimeTypes.VIDEO_MATROSKA, MimeTypes.VIDEO_MP4, MimeTypes.VIDEO_WEBM ->
            ProgressiveMediaSource.Factory(httpFactory, extractorsFactory).createMediaSource(mediaItem)
        else -> DefaultMediaSourceFactory(httpFactory, extractorsFactory).createMediaSource(mediaItem)
    }
}

@OptIn(UnstableApi::class)
private fun applyQualityToBuilder(
    builder: DefaultTrackSelector.Parameters.Builder,
    qualityKey: String,
): DefaultTrackSelector.Parameters.Builder = when (qualityKey) {
    "4k" -> builder.setMaxVideoSize(3840, 2160).setForceHighestSupportedBitrate(true)
    "1440p" -> builder.setMaxVideoSize(2560, 1440).setForceHighestSupportedBitrate(false)
    "1080p" -> builder.setMaxVideoSize(1920, 1080).setForceHighestSupportedBitrate(false)
    "720p" -> builder.setMaxVideoSize(1280, 720).setForceHighestSupportedBitrate(false)
    else -> builder.clearVideoSizeConstraints().setMaxVideoSize(3840, 2160)
        .setForceHighestSupportedBitrate(true)
}

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
private fun OsdIconButton(
    icon: ImageVector,
    contentDescription: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    active: Boolean = false,
    sizeDp: Int = 36,
    iconDp: Int = 18,
) {
    val interactionSource = remember { MutableInteractionSource() }
    val focused by interactionSource.collectIsFocusedAsState()
    val bg by animateColorAsState(
        targetValue = when {
            focused -> VelvetFocusPillFill
            active -> VelvetActivePillFill
            else -> Color.Transparent
        },
        animationSpec = tween(VelvetFocusDurationMs, easing = VelvetEaseOut),
        label = "osdIconBg",
    )

    Box(
        modifier = modifier
            .size(sizeDp.dp)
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
            modifier = Modifier.size(iconDp.dp),
            colorFilter = ColorFilter.tint(if (focused || active) VelvetFg else VelvetFg.copy(alpha = 0.88f)),
        )
    }
}

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
private fun OsdPillButton(
    label: String,
    active: Boolean,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    icon: ImageVector? = null,
) {
    val interactionSource = remember { MutableInteractionSource() }
    val focused by interactionSource.collectIsFocusedAsState()
    val shape = RoundedCornerShape(PillRadius)
    val bg by animateColorAsState(
        targetValue = when {
            focused -> VelvetFocusPillFill
            active -> VelvetActivePillFill
            else -> VelvetGlassSubtle
        },
        animationSpec = tween(VelvetFocusDurationMs, easing = VelvetEaseOut),
        label = "osdPillBg",
    )

    Row(
        modifier = modifier
            .height(36.dp)
            .clip(shape)
            .background(bg)
            .then(
                if (focused) Modifier.border(1.dp, VelvetFocusRing, shape) else Modifier,
            )
            .focusable(interactionSource = interactionSource)
            .clickable(interactionSource = interactionSource, indication = null, onClick = onClick)
            .padding(horizontal = 13.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        if (icon != null) {
            Image(
                imageVector = icon,
                contentDescription = null,
                modifier = Modifier.size(15.dp),
                colorFilter = ColorFilter.tint(VelvetFg),
            )
        }
        Text(
            text = label,
            color = if (focused || active) VelvetFg else VelvetFg.copy(alpha = 0.90f),
            fontSize = 12.sp,
            fontWeight = if (active) FontWeight.SemiBold else FontWeight.Medium,
            maxLines = 1,
        )
    }
}

private data class ParsedTracks(
    val audioOptions: List<AudioTrackOption>,
    val subtitleOptions: List<SubtitleTrackOption>,
    val audioRefs: Map<String, TrackGroupRef>,
    val subtitleRefs: Map<String, TrackGroupRef>,
)

@OptIn(UnstableApi::class)
private fun extractTrackOptions(tracks: Tracks, source: StreamSource): ParsedTracks {
    val audioOptions = mutableListOf<AudioTrackOption>()
    val subtitleOptions = mutableListOf<SubtitleTrackOption>()
    val audioRefs = mutableMapOf<String, TrackGroupRef>()
    val subtitleRefs = mutableMapOf<String, TrackGroupRef>()
    var anySubSelected = false

    tracks.groups.forEachIndexed { gIdx, group ->
        when (group.type) {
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
                    audioOptions += AudioTrackOption(
                        id = id,
                        label = baseName,
                        language = langCode,
                        channels = channels,
                        isSelected = group.isTrackSelected(tIdx),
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
    )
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
