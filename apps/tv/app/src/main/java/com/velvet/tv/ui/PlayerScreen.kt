package com.velvet.tv.ui

import android.view.LayoutInflater
import androidx.annotation.OptIn
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.focusable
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
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.ArrowBack
import androidx.compose.material.icons.rounded.Forward10
import androidx.compose.material.icons.rounded.Pause
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.material.icons.rounded.Replay10
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.media3.common.AudioAttributes
import androidx.media3.common.C
import androidx.media3.common.MediaItem as ExoMediaItem
import androidx.media3.common.Player
import androidx.media3.common.util.UnstableApi
import androidx.media3.exoplayer.DefaultRenderersFactory
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.exoplayer.trackselection.DefaultTrackSelector
import androidx.media3.ui.PlayerView
import androidx.tv.material3.Button
import androidx.tv.material3.ButtonDefaults
import androidx.tv.material3.ExperimentalTvMaterial3Api
import androidx.tv.material3.Icon
import androidx.tv.material3.MaterialTheme
import androidx.tv.material3.OutlinedButton
import androidx.tv.material3.Text
import com.velvet.tv.R
import com.velvet.tv.data.VelvetCoreBridge
import com.velvet.tv.model.ActiveStreamInfo
import com.velvet.tv.model.StreamSource
import com.velvet.tv.theme.VelvetAccent
import com.velvet.tv.theme.VelvetCanvas
import com.velvet.tv.theme.VelvetFg
import com.velvet.tv.theme.VelvetGlassBorder
import com.velvet.tv.theme.VelvetGlassStrong
import com.velvet.tv.theme.VelvetLive
import com.velvet.tv.theme.VelvetMuted
import com.velvet.tv.theme.VelvetStar
import kotlinx.coroutines.delay
import java.util.Locale

@OptIn(UnstableApi::class)
@kotlin.OptIn(ExperimentalTvMaterial3Api::class)
@Composable
fun PlayerScreen(
    bridge: VelvetCoreBridge,
    title: String,
    source: StreamSource,
    initialStreamInfo: ActiveStreamInfo,
    onExit: () -> Unit,
) {
    val context = LocalContext.current
    var isPlaying by remember { mutableStateOf(true) }
    var isBuffering by remember { mutableStateOf(true) }
    var positionMs by remember { mutableLongStateOf(0L) }
    var durationMs by remember { mutableLongStateOf(0L) }
    var showOverlay by remember { mutableStateOf(true) }
    var lastInteractionTick by remember { mutableLongStateOf(0L) }
    var liveStats by remember { mutableStateOf(initialStreamInfo) }

    val rootFocusRequester = remember { FocusRequester() }
    val playPauseRequester = remember { FocusRequester() }

    // Media3 ExoPlayer configured for Sony BRAVIA XR-55A80J 4K HDR10 / Dolby Vision passthrough
    val exoPlayer = remember(initialStreamInfo.streamUrl) {
        val renderersFactory = DefaultRenderersFactory(context)
            .setExtensionRendererMode(DefaultRenderersFactory.EXTENSION_RENDERER_MODE_PREFER)
            .setEnableDecoderFallback(true)

        val trackSelector = DefaultTrackSelector(context).apply {
            setParameters(
                buildUponParameters()
                    .setTunnelingEnabled(true)
                    .setMaxVideoSize(3840, 2160)
                    .setForceHighestSupportedBitrate(true)
            )
        }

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
                playWhenReady = true
                prepare()
            }
    }

    DisposableEffect(exoPlayer) {
        val listener = object : Player.Listener {
            override fun onIsPlayingChanged(playing: Boolean) {
                isPlaying = playing
            }

            override fun onPlaybackStateChanged(playbackState: Int) {
                isBuffering = playbackState == Player.STATE_BUFFERING
                if (exoPlayer.duration > 0) {
                    durationMs = exoPlayer.duration
                }
            }
        }
        exoPlayer.addListener(listener)
        onDispose {
            exoPlayer.removeListener(listener)
            exoPlayer.release()
        }
    }

    // Periodic playback position + P2P stream telemetry polling
    LaunchedEffect(exoPlayer) {
        while (true) {
            positionMs = exoPlayer.currentPosition.coerceAtLeast(0L)
            if (exoPlayer.duration > 0) durationMs = exoPlayer.duration
            bridge.getStreamStats(initialStreamInfo.infoHash)?.let { liveStats = it }
            delay(1000L)
        }
    }

    // Auto-hide controls after 5s of playback inactivity
    LaunchedEffect(showOverlay, isPlaying, lastInteractionTick) {
        if (showOverlay && isPlaying) {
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

    fun togglePlayPause() {
        if (exoPlayer.isPlaying) exoPlayer.pause() else exoPlayer.play()
        bumpOverlay()
    }

    fun seekBy(deltaMs: Long) {
        val target = (exoPlayer.currentPosition + deltaMs).coerceAtLeast(0L)
        val clamped = if (durationMs > 0) target.coerceAtMost(durationMs) else target
        exoPlayer.seekTo(clamped)
        positionMs = clamped
        bumpOverlay()
    }

    Box(
        modifier = Modifier
            .fillMaxSize()
            .background(VelvetCanvas)
            .focusRequester(rootFocusRequester)
            .focusable()
            .onPreviewKeyEvent { event ->
                if (event.type != KeyEventType.KeyDown) return@onPreviewKeyEvent false
                when (event.key) {
                    Key.Back, Key.Escape -> {
                        onExit()
                        true
                    }
                    Key.MediaPlayPause, Key.Spacebar -> {
                        togglePlayPause()
                        true
                    }
                    Key.DirectionCenter, Key.Enter -> {
                        if (!showOverlay) {
                            togglePlayPause()
                            true
                        } else {
                            false
                        }
                    }
                    Key.DirectionLeft, Key.MediaRewind -> {
                        seekBy(-10_000L)
                        true
                    }
                    Key.DirectionRight, Key.MediaFastForward -> {
                        seekBy(10_000L)
                        true
                    }
                    Key.DirectionUp, Key.DirectionDown -> {
                        bumpOverlay()
                        runCatching { playPauseRequester.requestFocus() }
                        true
                    }
                    else -> false
                }
            }
    ) {
        // Hardware SurfaceView for true 4K HDR10 / Dolby Vision output on BRAVIA OLED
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
            modifier = Modifier.fillMaxSize(),
        )

        if (isBuffering) {
            Box(
                modifier = Modifier
                    .align(Alignment.Center)
                    .clip(RoundedCornerShape(14.dp))
                    .background(VelvetGlassStrong)
                    .border(1.dp, VelvetGlassBorder, RoundedCornerShape(14.dp))
                    .padding(horizontal = 24.dp, vertical = 14.dp),
            ) {
                Text(
                    text = "Buffering ${source.quality}${source.hdr?.let { " $it" }.orEmpty()} • ${liveStats.peersLive} peers",
                    style = MaterialTheme.typography.titleMedium,
                    color = VelvetFg,
                )
            }
        }

        AnimatedVisibility(
            visible = showOverlay,
            enter = fadeIn(),
            exit = fadeOut(),
            modifier = Modifier.fillMaxSize(),
        ) {
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .background(
                        Brush.verticalGradient(
                            colorStops = arrayOf(
                                0.0f to VelvetCanvas.copy(alpha = 0.85f),
                                0.25f to Color.Transparent,
                                0.68f to Color.Transparent,
                                1.0f to VelvetCanvas.copy(alpha = 0.94f),
                            )
                        )
                    )
                    .padding(horizontal = 48.dp, vertical = 30.dp),
            ) {
                // Top bar: Back + Title + 4K HDR & Live P2P telemetry
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .align(Alignment.TopCenter),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween,
                ) {
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(16.dp),
                    ) {
                        OutlinedButton(onClick = onExit) {
                            Icon(Icons.AutoMirrored.Rounded.ArrowBack, contentDescription = "Exit Player")
                            Spacer(Modifier.width(6.dp))
                            Text("Exit")
                        }
                        Column {
                            Text(text = title, style = MaterialTheme.typography.titleLarge)
                            Text(
                                text = listOfNotNull(source.quality, source.hdr, source.codec, source.audio)
                                    .joinToString(" • "),
                                style = MaterialTheme.typography.labelMedium,
                                color = VelvetStar,
                            )
                        }
                    }

                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        modifier = Modifier
                            .clip(RoundedCornerShape(999.dp))
                            .background(VelvetGlassStrong)
                            .border(1.dp, VelvetGlassBorder, RoundedCornerShape(999.dp))
                            .padding(horizontal = 14.dp, vertical = 7.dp),
                    ) {
                        Box(
                            modifier = Modifier
                                .size(8.dp)
                                .clip(CircleShape)
                                .background(VelvetLive)
                        )
                        Spacer(Modifier.width(8.dp))
                        Text(
                            text = String.format(
                                Locale.US,
                                "%d peers • %.1f Mbps",
                                liveStats.peersLive,
                                liveStats.downloadSpeedMbps,
                            ),
                            style = MaterialTheme.typography.labelMedium,
                            color = VelvetFg,
                        )
                    }
                }

                // Bottom bar: Timeline + D-pad Transport Controls
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .align(Alignment.BottomCenter),
                ) {
                    val progress = if (durationMs > 0) {
                        (positionMs.toFloat() / durationMs.toFloat()).coerceIn(0f, 1f)
                    } else {
                        0f
                    }

                    Box(
                        modifier = Modifier
                            .fillMaxWidth()
                            .height(6.dp)
                            .clip(RoundedCornerShape(999.dp))
                            .background(VelvetGlassBorder)
                    ) {
                        Box(
                            modifier = Modifier
                                .fillMaxWidth(progress)
                                .height(6.dp)
                                .clip(RoundedCornerShape(999.dp))
                                .background(VelvetAccent)
                        )
                    }

                    Spacer(Modifier.height(10.dp))

                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Text(
                            text = "${formatDuration(positionMs)} / ${formatDuration(durationMs)}",
                            style = MaterialTheme.typography.labelLarge,
                            color = VelvetMuted,
                        )

                        Row(horizontalArrangement = Arrangement.spacedBy(14.dp)) {
                            OutlinedButton(onClick = { seekBy(-10_000L) }) {
                                Icon(Icons.Rounded.Replay10, contentDescription = "Rewind 10 seconds")
                                Spacer(Modifier.width(4.dp))
                                Text("-10s")
                            }

                            Button(
                                onClick = { togglePlayPause() },
                                modifier = Modifier.focusRequester(playPauseRequester),
                                colors = ButtonDefaults.colors(
                                    containerColor = VelvetAccent,
                                    contentColor = VelvetCanvas,
                                    focusedContainerColor = VelvetFg,
                                    focusedContentColor = VelvetCanvas,
                                ),
                            ) {
                                Icon(
                                    imageVector = if (isPlaying) Icons.Rounded.Pause else Icons.Rounded.PlayArrow,
                                    contentDescription = if (isPlaying) "Pause" else "Play",
                                )
                                Spacer(Modifier.width(6.dp))
                                Text(if (isPlaying) "Pause" else "Play")
                            }

                            OutlinedButton(onClick = { seekBy(10_000L) }) {
                                Icon(Icons.Rounded.Forward10, contentDescription = "Forward 10 seconds")
                                Spacer(Modifier.width(4.dp))
                                Text("+10s")
                            }
                        }

                        Text(
                            text = "D-Pad ◀ ▶ Seek 10s • OK Play/Pause",
                            style = MaterialTheme.typography.labelSmall,
                            color = VelvetMuted,
                        )
                    }
                }
            }
        }
    }
}

private fun formatDuration(ms: Long): String {
    val totalSeconds = (ms / 1000L).coerceAtLeast(0L)
    val hours = totalSeconds / 3600L
    val minutes = (totalSeconds % 3600L) / 60L
    val seconds = totalSeconds % 60L
    return if (hours > 0) {
        String.format(Locale.US, "%d:%02d:%02d", hours, minutes, seconds)
    } else {
        String.format(Locale.US, "%02d:%02d", minutes, seconds)
    }
}
