package com.velvet.tv.ui

import android.media.MediaCodecInfo
import android.media.MediaCodecList
import android.view.LayoutInflater
import androidx.annotation.OptIn
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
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
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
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
import androidx.media3.exoplayer.DefaultRenderersFactory
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.exoplayer.trackselection.DefaultTrackSelector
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
import com.velvet.tv.theme.VelvetLive
import com.velvet.tv.theme.VelvetMuted
import com.velvet.tv.theme.VelvetPopoverBorder
import com.velvet.tv.theme.VelvetPopoverGlass
import com.velvet.tv.theme.VelvetPureBlack
import com.velvet.tv.theme.VelvetRed
import com.velvet.tv.theme.VelvetSecondaryFill
import com.velvet.tv.ui.components.VelvetFrostedPopover
import com.velvet.tv.ui.components.VelvetIcons
import kotlinx.coroutines.delay
import java.util.Locale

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
) {
    val context = LocalContext.current
    var isPlaying by remember { mutableStateOf(true) }
    var isBuffering by remember { mutableStateOf(true) }
    var playbackError by remember { mutableStateOf<String?>(null) }
    var positionMs by remember { mutableLongStateOf(initialPositionMs.coerceAtLeast(0L)) }
    var bufferedMs by remember { mutableLongStateOf(0L) }
    var durationMs by remember { mutableLongStateOf(0L) }
    var volumeLevel by remember { mutableFloatStateOf(1f) }
    var speedIdx by remember { mutableIntStateOf(0) }

    var showOverlay by remember { mutableStateOf(true) }
    var showInfoBar by remember { mutableStateOf(false) }
    var activePopover by remember { mutableStateOf(PlayerPopover.None) }
    var selectedQualityKey by remember { mutableStateOf("auto") }
    var lastInteractionTick by remember { mutableLongStateOf(0L) }
    var liveStats by remember { mutableStateOf(initialStreamInfo) }
    var rootHasFocus by remember { mutableStateOf(true) }

    var audioTrackOptions by remember { mutableStateOf<List<AudioTrackOption>>(emptyList()) }
    var subtitleTrackOptions by remember { mutableStateOf<List<SubtitleTrackOption>>(emptyList()) }
    var audioTrackRefs by remember { mutableStateOf<Map<String, TrackGroupRef>>(emptyMap()) }
    var subtitleTrackRefs by remember { mutableStateOf<Map<String, TrackGroupRef>>(emptyMap()) }
    var selectedVariantId by remember { mutableStateOf("default") }
    var subtitleOffsetSec by remember { mutableFloatStateOf(0f) }
    var audioOffsetSec by remember { mutableFloatStateOf(0f) }

    val tunnelingSupported = remember { deviceSupportsSafeTunneling() }
    var useTunneling by remember { mutableStateOf(tunnelingSupported) }
    var attemptedTunnelFallback by remember { mutableStateOf(false) }

    val rootFocusRequester = remember { FocusRequester() }
    val playPauseRequester = remember { FocusRequester() }
    val audioSubsRequester = remember { FocusRequester() }
    val qualityRequester = remember { FocusRequester() }

    val trackSelector = remember(initialStreamInfo.streamUrl) {
        DefaultTrackSelector(context).apply {
            setParameters(
                buildUponParameters()
                    .setTunnelingEnabled(useTunneling)
                    .setMaxVideoSize(3840, 2160)
                    .setForceHighestSupportedBitrate(true)
            )
        }
    }

    // Media3 ExoPlayer configured for Dolby Vision Profiles 5/8 + HDMI eARC Atmos passthrough
    val exoPlayer = remember(initialStreamInfo.streamUrl) {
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
            .apply {
                setMediaItem(ExoMediaItem.fromUri(initialStreamInfo.streamUrl))
                if (initialPositionMs > 5_000L) {
                    seekTo(initialPositionMs)
                }
                playWhenReady = true
                prepare()
            }
    }

    DisposableEffect(exoPlayer) {
        val listener = object : Player.Listener {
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
                val parsed = extractTrackOptions(tracks, source)
                audioTrackOptions = parsed.audioOptions
                subtitleTrackOptions = parsed.subtitleOptions
                audioTrackRefs = parsed.audioRefs
                subtitleTrackRefs = parsed.subtitleRefs
            }

            override fun onPlayerError(error: PlaybackException) {
                if (useTunneling && !attemptedTunnelFallback) {
                    attemptedTunnelFallback = true
                    useTunneling = false
                    trackSelector.setParameters(
                        trackSelector.buildUponParameters()
                            .setTunnelingEnabled(false)
                    )
                    exoPlayer.prepare()
                    exoPlayer.playWhenReady = true
                } else {
                    isBuffering = false
                    playbackError = error.localizedMessage ?: "Playback failed"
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
        }
    }

    // Periodic playback position, progress sync & stream telemetry polling
    LaunchedEffect(exoPlayer) {
        var tick = 0
        while (true) {
            positionMs = exoPlayer.currentPosition.coerceAtLeast(0L)
            bufferedMs = exoPlayer.bufferedPosition.coerceAtLeast(positionMs)
            if (exoPlayer.duration > 0L) durationMs = exoPlayer.duration
            bridge.getStreamStats(initialStreamInfo.infoHash)?.let { liveStats = it }
            if (tick % 5 == 0 && durationMs > 0L && exoPlayer.isPlaying) {
                onProgressUpdate?.invoke(positionMs, durationMs)
            }
            tick += 1
            delay(1000L)
        }
    }

    // Auto-hide controls after 5s of playback inactivity when no popover is open
    LaunchedEffect(showOverlay, isPlaying, activePopover, lastInteractionTick) {
        if (showOverlay && isPlaying && activePopover == PlayerPopover.None) {
            delay(5000L)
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
        bumpOverlay()
    }

    fun applyQualityCap(opt: QualityOption) {
        selectedQualityKey = opt.key
        val builder = trackSelector.buildUponParameters()
        when (opt.key) {
            "4k" -> builder.setMaxVideoSize(3840, 2160).setForceHighestSupportedBitrate(true)
            "1440p" -> builder.setMaxVideoSize(2560, 1440).setForceHighestSupportedBitrate(false)
            "1080p" -> builder.setMaxVideoSize(1920, 1080).setForceHighestSupportedBitrate(false)
            "720p" -> builder.setMaxVideoSize(1280, 720).setForceHighestSupportedBitrate(false)
            else -> builder.clearVideoSizeConstraints().setMaxVideoSize(3840, 2160)
                .setForceHighestSupportedBitrate(true)
        }
        trackSelector.setParameters(builder)
        closePopover()
    }

    fun selectAudioTrack(option: AudioTrackOption) {
        val ref = audioTrackRefs[option.id]
        if (ref != null) {
            trackSelector.setParameters(
                trackSelector.buildUponParameters()
                    .setOverrideForType(TrackSelectionOverride(ref.group.mediaTrackGroup, ref.trackIndex))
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

    val tier = remember(source) { classifySourceTier(source) }
    val displayAudioTracks = remember(audioTrackOptions, source) {
        if (audioTrackOptions.isNotEmpty()) {
            audioTrackOptions
        } else {
            listOf(
                AudioTrackOption(
                    id = "fallback_orig",
                    label = "Original",
                    language = "und",
                    channels = source.audio ?: "2.0",
                    isSelected = true,
                )
            )
        }
    }
    val displaySubtitleTracks = remember(subtitleTrackOptions) {
        if (subtitleTrackOptions.isNotEmpty()) {
            subtitleTrackOptions
        } else {
            listOf(
                SubtitleTrackOption(id = "sub_off", label = "Off", language = "", isOff = true, isSelected = true)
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

    val topSubtitle = remember(episodeSubtitle, source) {
        episodeSubtitle?.takeIf { it.isNotBlank() }
            ?: listOfNotNull(source.quality, source.hdr, source.codec, source.audio)
                .joinToString(" • ")
    }

    val currentSpeed = PlaybackSpeeds[speedIdx]
    val speedLabel = if (currentSpeed == 1.0f) "1x" else "${currentSpeed}x"
    val qualityLabel = when (selectedQualityKey) {
        "4k" -> "4K"
        "1440p" -> "1440p"
        "1080p" -> "1080p"
        "720p" -> "720p"
        else -> "Auto ${source.quality}"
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
                        seekBy(-10_000L)
                        true
                    }
                    Key.MediaFastForward -> {
                        seekBy(10_000L)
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
                        if (activePopover == PlayerPopover.None && (!showOverlay || rootHasFocus)) {
                            seekBy(-10_000L)
                            true
                        } else {
                            false
                        }
                    }
                    Key.DirectionRight -> {
                        if (activePopover == PlayerPopover.None && (!showOverlay || rootHasFocus)) {
                            seekBy(10_000L)
                            true
                        } else {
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
            }
    ) {
        // Hardware SurfaceView for true 4K HDR10 / Dolby Vision output on Android TV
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

        // Compact buffering / error pill
        if (isBuffering && playbackError == null) {
            VelvetFrostedPopover(
                modifier = Modifier
                    .align(Alignment.Center)
                    .padding(horizontal = 20.dp),
            ) {
                Row(
                    modifier = Modifier.padding(horizontal = 20.dp, vertical = 11.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Box(
                        modifier = Modifier
                            .size(7.dp)
                            .clip(CircleShape)
                            .background(VelvetLive),
                    )
                    Text(
                        text = "Buffering ${source.quality}${source.hdr?.let { " $it" }.orEmpty()} • ${liveStats.peersLive} peers",
                        color = VelvetFg,
                        fontSize = 13.sp,
                        fontWeight = FontWeight.Medium,
                    )
                }
            }
        }

        playbackError?.let { err ->
            VelvetFrostedPopover(
                modifier = Modifier
                    .align(Alignment.Center)
                    .padding(horizontal = 32.dp),
            ) {
                Column(
                    modifier = Modifier.padding(horizontal = 24.dp, vertical = 18.dp),
                    horizontalAlignment = Alignment.CenterHorizontally,
                    verticalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    Text(
                        text = "Playback error",
                        color = VelvetFg,
                        fontSize = 15.sp,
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
                                exoPlayer.prepare()
                                exoPlayer.playWhenReady = true
                            },
                        )
                        OsdPillButton(
                            label = "Exit",
                            active = false,
                            onClick = onExit,
                        )
                    }
                }
            }
        }

        // Minimal transparent OSD fading over video
        AnimatedVisibility(
            visible = showOverlay || activePopover != PlayerPopover.None,
            enter = fadeIn(tween(180, easing = VelvetEaseOut)),
            exit = fadeOut(tween(150, easing = VelvetEaseOut)),
            modifier = Modifier.fillMaxSize(),
        ) {
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .background(
                        Brush.verticalGradient(
                            colorStops = arrayOf(
                                0.0f to VelvetPureBlack.copy(alpha = 0.72f),
                                0.20f to Color.Transparent,
                                0.70f to Color.Transparent,
                                1.0f to VelvetPureBlack.copy(alpha = 0.88f),
                            )
                        )
                    )
                    .padding(horizontal = 36.dp, vertical = 26.dp),
            ) {
                // Top bar: Back + Title/Episode + Paused pill + optional info telemetry
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .align(Alignment.TopCenter),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween,
                ) {
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(14.dp),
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
                                fontSize = 18.sp,
                                fontWeight = FontWeight.SemiBold,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                            if (topSubtitle.isNotBlank()) {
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

                    // Center Paused pill (matching tv-player-subs.png)
                    if (!isPlaying && !isBuffering) {
                        Box(
                            modifier = Modifier
                                .clip(RoundedCornerShape(PillRadius))
                                .background(VelvetPopoverGlass)
                                .border(1.dp, VelvetPopoverBorder, RoundedCornerShape(PillRadius))
                                .padding(horizontal = 16.dp, vertical = 5.dp),
                        ) {
                            Text(
                                text = "Paused",
                                color = VelvetFg,
                                fontSize = 12.sp,
                                fontWeight = FontWeight.Medium,
                            )
                        }
                    }

                    // Spacer / optional info readout on right
                    Box(
                        modifier = Modifier.weight(1f),
                        contentAlignment = Alignment.CenterEnd,
                    ) {
                        if (showInfoBar) {
                            Box(
                                modifier = Modifier
                                    .clip(RoundedCornerShape(PillRadius))
                                    .background(VelvetPopoverGlass)
                                    .border(1.dp, VelvetPopoverBorder, RoundedCornerShape(PillRadius))
                                    .padding(horizontal = 12.dp, vertical = 5.dp),
                            ) {
                                Text(
                                    text = String.format(
                                        Locale.US,
                                        "%s • %d peers • %.1f Mbps%s",
                                        tier.label,
                                        liveStats.peersLive,
                                        liveStats.downloadSpeedMbps,
                                        if (useTunneling) " • Tunneled" else "",
                                    ),
                                    color = VelvetFg,
                                    fontSize = 11.sp,
                                )
                            }
                        }
                    }
                }

                // Frosted Popovers anchored cleanly above the bottom control strip
                AnimatedVisibility(
                    visible = activePopover == PlayerPopover.AudioSubtitles,
                    enter = fadeIn(tween(160, easing = VelvetEaseOut)),
                    exit = fadeOut(tween(120, easing = VelvetEaseOut)),
                    modifier = Modifier
                        .align(Alignment.BottomEnd)
                        .padding(bottom = 78.dp, end = 120.dp),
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
                    enter = fadeIn(tween(160, easing = VelvetEaseOut)),
                    exit = fadeOut(tween(120, easing = VelvetEaseOut)),
                    modifier = Modifier
                        .align(Alignment.BottomEnd)
                        .padding(bottom = 78.dp, end = 18.dp),
                ) {
                    VideoQualityPopover(
                        options = DefaultQualityOptions,
                        selectedKey = selectedQualityKey,
                        activeStreamBadge = source.quality,
                        onSelectQuality = ::applyQualityCap,
                        onOpenSourceChooser = {
                            activePopover = PlayerPopover.None
                            onOpenSourceChooser?.invoke()
                        },
                    )
                }

                // Bottom scrub bar + icon control strip
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .align(Alignment.BottomCenter),
                ) {
                    val progress = if (durationMs > 0L) {
                        (positionMs.toFloat() / durationMs.toFloat()).coerceIn(0f, 1f)
                    } else 0f
                    val buffered = if (durationMs > 0L) {
                        (bufferedMs.toFloat() / durationMs.toFloat()).coerceIn(progress, 1f)
                    } else 0f
                    val remainingMs = (durationMs - positionMs).coerceAtLeast(0L)

                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.End,
                    ) {
                        Text(
                            text = if (durationMs > 0L) "-${formatDuration(remainingMs)}" else "--:--",
                            color = VelvetMuted,
                            fontSize = 11.sp,
                            fontWeight = FontWeight.Medium,
                        )
                    }

                    Spacer(Modifier.height(4.dp))

                    // Thin #E50914 scrub bar directly over bottom gradient fade
                    Box(
                        modifier = Modifier
                            .fillMaxWidth()
                            .height(3.dp)
                            .clip(RoundedCornerShape(PillRadius))
                            .background(Color(0x38FFFFFF)),
                    ) {
                        Box(
                            modifier = Modifier
                                .fillMaxWidth(buffered)
                                .height(3.dp)
                                .clip(RoundedCornerShape(PillRadius))
                                .background(Color(0xCCFFFFFF)),
                        )
                        Box(
                            modifier = Modifier
                                .fillMaxWidth(progress)
                                .height(3.dp)
                                .clip(RoundedCornerShape(PillRadius))
                                .background(VelvetRed),
                        )
                    }

                    Spacer(Modifier.height(14.dp))

                    // Clean icon strip matching finalized Figma mockups
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.SpaceBetween,
                    ) {
                        // Left transport cluster
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                        ) {
                            OsdIconButton(
                                icon = if (isPlaying) VelvetIcons.Pause else VelvetIcons.Play,
                                contentDescription = if (isPlaying) "Pause" else "Play",
                                onClick = ::togglePlayPause,
                                modifier = Modifier.focusRequester(playPauseRequester),
                            )
                            OsdTextIconButton(
                                label = "-10",
                                contentDescription = "Rewind 10 seconds",
                                onClick = { seekBy(-10_000L) },
                            )
                            OsdTextIconButton(
                                label = "+10",
                                contentDescription = "Forward 10 seconds",
                                onClick = { seekBy(10_000L) },
                            )
                            OsdIconButton(
                                icon = VelvetIcons.Volume,
                                contentDescription = "Toggle mute",
                                onClick = {
                                    volumeLevel = if (volumeLevel > 0f) 0f else 1f
                                    exoPlayer.volume = volumeLevel
                                    bumpOverlay()
                                },
                            )
                            // Thin volume indicator matching screenshot
                            Box(
                                modifier = Modifier
                                    .width(56.dp)
                                    .height(3.dp)
                                    .clip(RoundedCornerShape(PillRadius))
                                    .background(Color(0x38FFFFFF)),
                            ) {
                                Box(
                                    modifier = Modifier
                                        .fillMaxWidth(volumeLevel)
                                        .height(3.dp)
                                        .clip(RoundedCornerShape(PillRadius))
                                        .background(VelvetRed),
                                )
                            }
                            Text(
                                text = "${(volumeLevel * 100).toInt()}%",
                                color = VelvetMuted,
                                fontSize = 11.sp,
                                modifier = Modifier.padding(start = 2.dp, end = 6.dp),
                            )
                            Text(
                                text = formatDuration(positionMs),
                                color = VelvetFg,
                                fontSize = 12.sp,
                                fontWeight = FontWeight.Medium,
                            )
                        }

                        // Right control cluster
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                        ) {
                            Text(
                                text = tier.label,
                                color = VelvetMuted,
                                fontSize = 11.sp,
                                fontWeight = FontWeight.SemiBold,
                                modifier = Modifier.padding(end = 2.dp),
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
                            OsdPillButton(
                                icon = VelvetIcons.Subtitles,
                                label = "Audio & Subtitles",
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
                                    icon = VelvetIcons.ArrowRight,
                                    contentDescription = "Source Chooser",
                                    onClick = {
                                        activePopover = PlayerPopover.None
                                        onOpenSourceChooser?.invoke()
                                    },
                                )
                            }
                        }
                    }
                }
            }
        }
    }
}

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
private fun OsdIconButton(
    icon: ImageVector,
    contentDescription: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    active: Boolean = false,
) {
    val interactionSource = remember { MutableInteractionSource() }
    val focused by interactionSource.collectIsFocusedAsState()

    Box(
        modifier = modifier
            .size(34.dp)
            .clip(CircleShape)
            .background(
                when {
                    focused -> Color(0x36FFFFFF)
                    active -> VelvetActivePillFill
                    else -> Color.Transparent
                }
            )
            .then(
                if (focused) Modifier.border(1.5.dp, VelvetFg, CircleShape) else Modifier
            )
            .focusable(interactionSource = interactionSource)
            .clickable(interactionSource = interactionSource, indication = null, onClick = onClick),
        contentAlignment = Alignment.Center,
    ) {
        Image(
            imageVector = icon,
            contentDescription = contentDescription,
            modifier = Modifier.size(18.dp),
            colorFilter = ColorFilter.tint(if (focused || active) VelvetFg else VelvetFg.copy(alpha = 0.88f)),
        )
    }
}

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
private fun OsdTextIconButton(
    label: String,
    contentDescription: String,
    onClick: () -> Unit,
) {
    val interactionSource = remember { MutableInteractionSource() }
    val focused by interactionSource.collectIsFocusedAsState()

    Box(
        modifier = Modifier
            .height(34.dp)
            .clip(RoundedCornerShape(PillRadius))
            .background(if (focused) Color(0x36FFFFFF) else Color.Transparent)
            .then(
                if (focused) Modifier.border(1.5.dp, VelvetFg, RoundedCornerShape(PillRadius)) else Modifier
            )
            .focusable(interactionSource = interactionSource)
            .clickable(interactionSource = interactionSource, indication = null, onClick = onClick)
            .padding(horizontal = 8.dp),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            text = label,
            color = if (focused) VelvetFg else VelvetFg.copy(alpha = 0.88f),
            fontSize = 11.sp,
            fontWeight = FontWeight.SemiBold,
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
    val bg = when {
        focused -> Color(0x36FFFFFF)
        active -> VelvetActivePillFill
        else -> VelvetSecondaryFill.copy(alpha = 0.08f)
    }

    Row(
        modifier = modifier
            .height(34.dp)
            .clip(shape)
            .background(bg)
            .then(
                if (focused) Modifier.border(1.5.dp, VelvetFg, shape) else Modifier
            )
            .focusable(interactionSource = interactionSource)
            .clickable(interactionSource = interactionSource, indication = null, onClick = onClick)
            .padding(horizontal = 12.dp),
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
        )
    ) + subtitleOptions

    return ParsedTracks(
        audioOptions = audioOptions,
        subtitleOptions = finalSubtitles,
        audioRefs = audioRefs,
        subtitleRefs = subtitleRefs,
    )
}

/**
 * Checks whether the device exposes a hardware tunneled decoder for Dolby Vision / HEVC.
 * Returns false on emulators or incompatible decoders so playback never fails on init.
 */
private fun deviceSupportsSafeTunneling(): Boolean {
    return runCatching {
        val list = MediaCodecList(MediaCodecList.ALL_CODECS)
        list.codecInfos.any { info ->
            if (info.isEncoder) return@any false
            val isHw = if (android.os.Build.VERSION.SDK_INT >= android.os.Build.VERSION_CODES.Q) {
                info.isHardwareAccelerated
            } else {
                !info.name.lowercase().startsWith("omx.google.") && !info.name.lowercase().startsWith("c2.android.")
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
