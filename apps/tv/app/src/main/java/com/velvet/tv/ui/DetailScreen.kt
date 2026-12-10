package com.velvet.tv.ui

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.ArrowBack
import androidx.compose.material.icons.rounded.HighQuality
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.material.icons.rounded.Star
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
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.tv.foundation.lazy.list.TvLazyColumn
import androidx.tv.foundation.lazy.list.TvLazyRow
import androidx.tv.foundation.lazy.list.items
import androidx.tv.material3.Border
import androidx.tv.material3.Button
import androidx.tv.material3.ButtonDefaults
import androidx.tv.material3.ClickableSurfaceDefaults
import androidx.tv.material3.ExperimentalTvMaterial3Api
import androidx.tv.material3.Icon
import androidx.tv.material3.MaterialTheme
import androidx.tv.material3.OutlinedButton
import androidx.tv.material3.Surface
import androidx.tv.material3.Text
import coil.compose.AsyncImage
import com.velvet.tv.data.VelvetCoreBridge
import com.velvet.tv.model.ActiveStreamInfo
import com.velvet.tv.model.EpisodeItem
import com.velvet.tv.model.MediaDetail
import com.velvet.tv.model.StreamSource
import com.velvet.tv.theme.VelvetAccent
import com.velvet.tv.theme.VelvetCanvas
import com.velvet.tv.theme.VelvetElevated
import com.velvet.tv.theme.VelvetFaint
import com.velvet.tv.theme.VelvetFg
import com.velvet.tv.theme.VelvetFocusBorderWidth
import com.velvet.tv.theme.VelvetGlass
import com.velvet.tv.theme.VelvetGlassBorder
import com.velvet.tv.theme.VelvetGlassChip
import com.velvet.tv.theme.VelvetLive
import com.velvet.tv.theme.VelvetMuted
import com.velvet.tv.theme.VelvetStar
import com.velvet.tv.theme.VelvetSurface
import kotlinx.coroutines.launch
import java.util.Locale

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
fun DetailScreen(
    bridge: VelvetCoreBridge,
    mediaType: String,
    mediaId: Long,
    onBack: () -> Unit,
    onPlayStream: (title: String, source: StreamSource, activeInfo: ActiveStreamInfo) -> Unit,
) {
    val scope = rememberCoroutineScope()
    var detail by remember { mutableStateOf<MediaDetail?>(null) }
    var selectedSeason by remember { mutableIntStateOf(1) }
    var episodes by remember { mutableStateOf<List<EpisodeItem>>(emptyList()) }
    var selectedEpisode by remember { mutableIntStateOf(1) }
    var streams by remember { mutableStateOf<List<StreamSource>>(emptyList()) }
    var loadingStreams by remember { mutableStateOf(false) }
    var startingStreamId by remember { mutableStateOf<String?>(null) }
    var statusMessage by remember { mutableStateOf<String?>(null) }
    val playBestRequester = remember { FocusRequester() }

    LaunchedEffect(mediaType, mediaId) {
        statusMessage = null
        runCatching { bridge.getMediaDetail(mediaType, mediaId) }
            .onSuccess { loaded ->
                detail = loaded
                if (loaded.seasons.isNotEmpty()) {
                    selectedSeason = loaded.seasons.first().seasonNumber
                }
            }
            .onFailure { statusMessage = it.message ?: "Failed to load details" }
    }

    // Load season episodes for TV series
    LaunchedEffect(detail?.id, selectedSeason) {
        val current = detail ?: return@LaunchedEffect
        if (current.mediaType == "tv") {
            runCatching { bridge.getSeasonEpisodes(current.id, selectedSeason) }
                .onSuccess { eps ->
                    episodes = eps
                    selectedEpisode = eps.firstOrNull()?.episodeNumber ?: 1
                }
        }
    }

    // Resolve streams whenever imdbId or selected season/episode changes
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
            runCatching { playBestRequester.requestFocus() }
        }
    }

    fun launchSource(source: StreamSource) {
        val current = detail ?: return
        val displayTitle = if (current.mediaType == "tv") {
            "${current.title} • S%02dE%02d".format(selectedSeason, selectedEpisode)
        } else {
            current.title
        }
        scope.launch {
            startingStreamId = source.id
            statusMessage = "Starting P2P Range stream (${source.quality}${source.hdr?.let { " $it" }.orEmpty()})..."
            runCatching { bridge.startStream(source) }
                .onSuccess { active ->
                    startingStreamId = null
                    statusMessage = null
                    onPlayStream(displayTitle, source, active)
                }
                .onFailure { err ->
                    startingStreamId = null
                    statusMessage = "Stream start failed: ${err.message}"
                }
        }
    }

    Box(
        modifier = Modifier
            .fillMaxSize()
            .background(VelvetCanvas)
    ) {
        val current = detail
        if (current == null) {
            Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                Text(
                    text = statusMessage ?: "Loading title...",
                    style = MaterialTheme.typography.bodyLarge,
                    color = VelvetMuted,
                )
            }
            return@Box
        }

        // Full-bleed backdrop
        AsyncImage(
            model = current.backdropUrl ?: current.posterUrl,
            contentDescription = current.title,
            contentScale = ContentScale.Crop,
            modifier = Modifier
                .fillMaxWidth()
                .height(420.dp),
        )
        Box(
            modifier = Modifier
                .fillMaxSize()
                .background(
                    Brush.verticalGradient(
                        colorStops = arrayOf(
                            0.0f to VelvetCanvas.copy(alpha = 0.45f),
                            0.45f to VelvetCanvas.copy(alpha = 0.88f),
                            0.72f to VelvetCanvas,
                            1.0f to VelvetCanvas,
                        )
                    )
                )
        )

        val bestStream = remember(streams) { bridge.pickBest4kHdrStream(streams) }

        TvLazyColumn(
            modifier = Modifier.fillMaxSize(),
            contentPadding = PaddingValues(horizontal = 48.dp, vertical = 28.dp),
            verticalArrangement = Arrangement.spacedBy(24.dp),
        ) {
            item(key = "header_actions") {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(16.dp),
                ) {
                    OutlinedButton(onClick = onBack) {
                        Icon(Icons.AutoMirrored.Rounded.ArrowBack, contentDescription = "Back")
                        Spacer(Modifier.width(6.dp))
                        Text("Back")
                    }
                    if (!statusMessage.isNullOrBlank()) {
                        Text(
                            text = statusMessage.orEmpty(),
                            style = MaterialTheme.typography.bodyMedium,
                            color = VelvetAccent,
                        )
                    }
                }
            }

            item(key = "metadata_block") {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(28.dp),
                    verticalAlignment = Alignment.Top,
                ) {
                    AsyncImage(
                        model = current.posterUrl,
                        contentDescription = current.title,
                        contentScale = ContentScale.Crop,
                        modifier = Modifier
                            .width(170.dp)
                            .aspectRatio(2f / 3f)
                            .clip(RoundedCornerShape(14.dp))
                            .border(1.dp, VelvetGlassBorder, RoundedCornerShape(14.dp)),
                    )

                    Column(modifier = Modifier.weight(1f)) {
                        Text(text = current.title, style = MaterialTheme.typography.displayMedium)
                        current.tagline?.let { tagline ->
                            Spacer(Modifier.height(4.dp))
                            Text(text = tagline, style = MaterialTheme.typography.bodyLarge, color = VelvetMuted)
                        }

                        Spacer(Modifier.height(10.dp))

                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(14.dp),
                        ) {
                            current.year?.let { Text(it, color = VelvetFg, style = MaterialTheme.typography.labelLarge) }
                            current.runtime?.let { Text("${it}m", color = VelvetMuted, style = MaterialTheme.typography.labelLarge) }
                            if (current.rating > 0.0) {
                                Row(verticalAlignment = Alignment.CenterVertically) {
                                    Icon(
                                        Icons.Rounded.Star,
                                        contentDescription = null,
                                        tint = VelvetStar,
                                        modifier = Modifier.size(16.dp),
                                    )
                                    Spacer(Modifier.width(4.dp))
                                    Text(
                                        String.format(Locale.US, "%.1f", current.rating),
                                        color = VelvetStar,
                                        style = MaterialTheme.typography.labelLarge,
                                    )
                                }
                            }
                            if (current.genres.isNotEmpty()) {
                                Text(
                                    text = current.genres.take(3).joinToString(" • "),
                                    color = VelvetMuted,
                                    style = MaterialTheme.typography.labelMedium,
                                )
                            }
                        }

                        Spacer(Modifier.height(12.dp))
                        Text(
                            text = current.overview,
                            style = MaterialTheme.typography.bodyLarge,
                            maxLines = 4,
                            overflow = TextOverflow.Ellipsis,
                        )

                        Spacer(Modifier.height(20.dp))

                        // 1-Click Play Best 4K HDR CTA
                        Row(horizontalArrangement = Arrangement.spacedBy(14.dp)) {
                            Button(
                                onClick = { bestStream?.let { launchSource(it) } },
                                enabled = bestStream != null && startingStreamId == null,
                                modifier = Modifier.focusRequester(playBestRequester),
                                colors = ButtonDefaults.colors(
                                    containerColor = VelvetAccent,
                                    contentColor = VelvetCanvas,
                                    focusedContainerColor = VelvetFg,
                                    focusedContentColor = VelvetCanvas,
                                ),
                            ) {
                                Icon(Icons.Rounded.PlayArrow, contentDescription = null, modifier = Modifier.size(22.dp))
                                Spacer(Modifier.width(8.dp))
                                val badge = bestStream?.let {
                                    listOfNotNull(it.quality, it.hdr).joinToString(" ")
                                } ?: "4K HDR"
                                Text(
                                    text = if (startingStreamId != null) "Buffering..." else "Play Best $badge",
                                    fontWeight = FontWeight.Bold,
                                )
                            }
                        }
                    }
                }
            }

            // Season & Episode Selector (TV Series)
            if (current.mediaType == "tv" && current.seasons.isNotEmpty()) {
                item(key = "season_selector") {
                    Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                        Text("Seasons", style = MaterialTheme.typography.titleLarge)
                        TvLazyRow(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                            items(current.seasons, key = { it.seasonNumber }) { season ->
                                val isSelected = season.seasonNumber == selectedSeason
                                Surface(
                                    onClick = { selectedSeason = season.seasonNumber },
                                    shape = ClickableSurfaceDefaults.shape(RoundedCornerShape(10.dp)),
                                    colors = ClickableSurfaceDefaults.colors(
                                        containerColor = if (isSelected) VelvetAccent.copy(alpha = 0.22f) else VelvetSurface,
                                        focusedContainerColor = VelvetElevated,
                                    ),
                                    border = ClickableSurfaceDefaults.border(
                                        border = Border(
                                            BorderStroke(1.dp, if (isSelected) VelvetAccent else VelvetGlassBorder),
                                            shape = RoundedCornerShape(10.dp),
                                        ),
                                        focusedBorder = Border(
                                            BorderStroke(VelvetFocusBorderWidth, VelvetAccent),
                                            shape = RoundedCornerShape(10.dp),
                                        ),
                                    ),
                                ) {
                                    Text(
                                        text = "S${season.seasonNumber} (${season.episodeCount})",
                                        style = MaterialTheme.typography.labelLarge,
                                        color = if (isSelected) VelvetAccent else VelvetFg,
                                        modifier = Modifier.padding(horizontal = 16.dp, vertical = 10.dp),
                                    )
                                }
                            }
                        }

                        if (episodes.isNotEmpty()) {
                            TvLazyRow(horizontalArrangement = Arrangement.spacedBy(14.dp)) {
                                items(episodes, key = { it.episodeNumber }) { ep ->
                                    val isSelected = ep.episodeNumber == selectedEpisode
                                    Surface(
                                        onClick = { selectedEpisode = ep.episodeNumber },
                                        modifier = Modifier.width(240.dp),
                                        shape = ClickableSurfaceDefaults.shape(RoundedCornerShape(12.dp)),
                                        colors = ClickableSurfaceDefaults.colors(
                                            containerColor = if (isSelected) VelvetElevated else VelvetSurface,
                                            focusedContainerColor = VelvetElevated,
                                        ),
                                        border = ClickableSurfaceDefaults.border(
                                            border = Border(
                                                BorderStroke(1.dp, if (isSelected) VelvetAccent else VelvetGlassBorder),
                                                shape = RoundedCornerShape(12.dp),
                                            ),
                                            focusedBorder = Border(
                                                BorderStroke(VelvetFocusBorderWidth, VelvetAccent),
                                                shape = RoundedCornerShape(12.dp),
                                            ),
                                        ),
                                    ) {
                                        Column(Modifier.padding(12.dp)) {
                                            Text(
                                                text = "E%02d • %s".format(ep.episodeNumber, ep.name),
                                                style = MaterialTheme.typography.labelLarge,
                                                color = if (isSelected) VelvetAccent else VelvetFg,
                                                maxLines = 1,
                                                overflow = TextOverflow.Ellipsis,
                                            )
                                            Spacer(Modifier.height(4.dp))
                                            Text(
                                                text = ep.overview,
                                                style = MaterialTheme.typography.labelSmall,
                                                color = VelvetMuted,
                                                maxLines = 2,
                                                overflow = TextOverflow.Ellipsis,
                                            )
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }

            // Stream Quality Picker
            item(key = "stream_picker_header") {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    Icon(Icons.Rounded.HighQuality, contentDescription = null, tint = VelvetAccent)
                    Text(
                        text = if (loadingStreams) "Resolving 4K HDR Streams..." else "Available Streams (${streams.size})",
                        style = MaterialTheme.typography.titleLarge,
                    )
                }
            }

            items(streams, key = { it.id }) { source ->
                StreamSourceRow(
                    source = source,
                    isStarting = startingStreamId == source.id,
                    onClick = { launchSource(source) },
                )
            }
        }
    }
}

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
private fun StreamSourceRow(
    source: StreamSource,
    isStarting: Boolean,
    onClick: () -> Unit,
) {
    Surface(
        onClick = onClick,
        modifier = Modifier.fillMaxWidth(),
        shape = ClickableSurfaceDefaults.shape(RoundedCornerShape(14.dp)),
        colors = ClickableSurfaceDefaults.colors(
            containerColor = VelvetSurface,
            focusedContainerColor = VelvetElevated,
        ),
        border = ClickableSurfaceDefaults.border(
            border = Border(BorderStroke(1.dp, VelvetGlassBorder), shape = RoundedCornerShape(14.dp)),
            focusedBorder = Border(
                BorderStroke(VelvetFocusBorderWidth, VelvetAccent),
                shape = RoundedCornerShape(14.dp),
            ),
        ),
    ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 20.dp, vertical = 14.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Column(modifier = Modifier.weight(1f)) {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    StreamPill(
                        text = source.quality,
                        accentColor = if (source.quality == "4K") VelvetAccent else VelvetMuted,
                    )
                    source.hdr?.let { StreamPill(text = it, accentColor = VelvetStar) }
                    source.codec?.let { StreamPill(text = it, accentColor = VelvetFg) }
                    source.audio?.let { StreamPill(text = it, accentColor = VelvetMuted) }
                }
                Spacer(Modifier.height(6.dp))
                Text(
                    text = source.filename ?: source.title,
                    style = MaterialTheme.typography.bodyMedium,
                    color = VelvetFg,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                Text(
                    text = "${source.provider}${source.sizeLabel?.let { " • $it" }.orEmpty()}",
                    style = MaterialTheme.typography.labelSmall,
                    color = VelvetFaint,
                )
            }

            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(16.dp),
            ) {
                Text(
                    text = "${source.seeders} peers",
                    style = MaterialTheme.typography.labelLarge,
                    color = if (source.seeders >= 20) VelvetLive else VelvetMuted,
                )
                Text(
                    text = if (isStarting) "Starting..." else "Play",
                    style = MaterialTheme.typography.labelLarge,
                    color = VelvetAccent,
                )
            }
        }
    }
}

@Composable
private fun StreamPill(text: String, accentColor: Color) {
    Text(
        text = text,
        style = MaterialTheme.typography.labelSmall,
        color = accentColor,
        modifier = Modifier
            .clip(RoundedCornerShape(6.dp))
            .background(VelvetGlassChip)
            .border(1.dp, VelvetGlassBorder, RoundedCornerShape(6.dp))
            .padding(horizontal = 8.dp, vertical = 3.dp),
    )
}
