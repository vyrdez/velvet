package com.velvet.tv.ui

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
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
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Info
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.material.icons.rounded.Search
import androidx.compose.material.icons.rounded.Star
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.scale
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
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
import com.velvet.tv.data.BridgeMode
import com.velvet.tv.data.VelvetCoreBridge
import com.velvet.tv.model.HomeFeed
import com.velvet.tv.model.MediaItem
import com.velvet.tv.theme.VelvetAccent
import com.velvet.tv.theme.VelvetCanvas
import com.velvet.tv.theme.VelvetElevated
import com.velvet.tv.theme.VelvetFaint
import com.velvet.tv.theme.VelvetFg
import com.velvet.tv.theme.VelvetFocusBorderWidth
import com.velvet.tv.theme.VelvetFocusScale
import com.velvet.tv.theme.VelvetGlass
import com.velvet.tv.theme.VelvetGlassBorder
import com.velvet.tv.theme.VelvetGlassChip
import com.velvet.tv.theme.VelvetGlassEasing
import com.velvet.tv.theme.VelvetLive
import com.velvet.tv.theme.VelvetMuted
import com.velvet.tv.theme.VelvetStar
import com.velvet.tv.theme.VelvetSurface
import java.util.Locale

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
fun HomeScreen(
    bridge: VelvetCoreBridge,
    onOpenDetail: (mediaType: String, id: Long) -> Unit,
    onOpenSearch: () -> Unit,
) {
    var feed by remember { mutableStateOf<HomeFeed?>(null) }
    var errorMessage by remember { mutableStateOf<String?>(null) }
    var isLoading by remember { mutableStateOf(true) }
    var spotlightItem by remember { mutableStateOf<MediaItem?>(null) }
    val heroPlayRequester = remember { FocusRequester() }

    LaunchedEffect(Unit) {
        isLoading = true
        errorMessage = null
        runCatching { bridge.getHomeFeed() }
            .onSuccess { loaded ->
                feed = loaded
                spotlightItem = loaded.hero ?: loaded.trendingAll.firstOrNull()
            }
            .onFailure { err ->
                errorMessage = err.message ?: "Failed to load Velvet feed"
            }
        isLoading = false
    }

    LaunchedEffect(feed != null) {
        if (feed != null) {
            runCatching { heroPlayRequester.requestFocus() }
        }
    }

    Box(
        modifier = Modifier
            .fillMaxSize()
            .background(VelvetCanvas)
    ) {
        when {
            isLoading -> {
                Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                    Column(horizontalAlignment = Alignment.CenterHorizontally) {
                        VelvetBrandWordmark()
                        Spacer(Modifier.height(14.dp))
                        Text(
                            text = "Connecting to Velvet Core...",
                            style = MaterialTheme.typography.bodyLarge,
                            color = VelvetMuted,
                        )
                    }
                }
            }

            errorMessage != null -> {
                Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                    Column(
                        horizontalAlignment = Alignment.CenterHorizontally,
                        modifier = Modifier
                            .clip(RoundedCornerShape(18.dp))
                            .background(VelvetSurface)
                            .border(1.dp, VelvetGlassBorder, RoundedCornerShape(18.dp))
                            .padding(32.dp)
                    ) {
                        VelvetBrandWordmark()
                        Spacer(Modifier.height(12.dp))
                        Text(
                            text = errorMessage.orEmpty(),
                            style = MaterialTheme.typography.bodyLarge,
                            color = VelvetMuted,
                        )
                        Spacer(Modifier.height(18.dp))
                        Button(
                            onClick = onOpenSearch,
                            colors = ButtonDefaults.colors(
                                containerColor = VelvetAccent,
                                contentColor = VelvetCanvas,
                            ),
                        ) {
                            Text("Open Search")
                        }
                    }
                }
            }

            feed != null -> {
                val homeFeed = feed!!
                val activeHero = spotlightItem ?: homeFeed.hero

                TvLazyColumn(
                    modifier = Modifier.fillMaxSize(),
                    contentPadding = PaddingValues(bottom = 56.dp),
                    verticalArrangement = Arrangement.spacedBy(26.dp),
                ) {
                    if (activeHero != null) {
                        item(key = "hero_spotlight") {
                            HeroSpotlight(
                                item = activeHero,
                                bridgeMode = bridge.activeMode,
                                playFocusRequester = heroPlayRequester,
                                onPlay = { onOpenDetail(activeHero.mediaType, activeHero.id) },
                                onDetails = { onOpenDetail(activeHero.mediaType, activeHero.id) },
                                onSearch = onOpenSearch,
                            )
                        }
                    }

                    val rails = listOf(
                        "Trending Now" to homeFeed.trendingAll,
                        "Trending Movies" to homeFeed.trendingMovies,
                        "Trending Series" to homeFeed.trendingTv,
                        "Top Rated Movies" to homeFeed.topRatedMovies,
                        "Top Rated Series" to homeFeed.topRatedTv,
                        "Now Playing" to homeFeed.nowPlaying,
                    ).filter { it.second.isNotEmpty() }

                    items(rails, key = { it.first }) { (title, items) ->
                        PosterRail(
                            title = title,
                            items = items,
                            onItemFocused = { focused -> spotlightItem = focused },
                            onItemClick = { clicked -> onOpenDetail(clicked.mediaType, clicked.id) },
                        )
                    }
                }
            }
        }
    }
}

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
private fun HeroSpotlight(
    item: MediaItem,
    bridgeMode: BridgeMode,
    playFocusRequester: FocusRequester,
    onPlay: () -> Unit,
    onDetails: () -> Unit,
    onSearch: () -> Unit,
) {
    Box(
        modifier = Modifier
            .fillMaxWidth()
            .height(430.dp)
            .background(VelvetCanvas)
    ) {
        AsyncImage(
            model = item.backdropUrl ?: item.posterUrl,
            contentDescription = item.title,
            contentScale = ContentScale.Crop,
            modifier = Modifier.fillMaxSize(),
        )

        // Multi-stop OLED vignettes (left-to-right + bottom-to-top)
        Box(
            modifier = Modifier
                .fillMaxSize()
                .background(
                    Brush.horizontalGradient(
                        colorStops = arrayOf(
                            0.0f to VelvetCanvas.copy(alpha = 0.96f),
                            0.42f to VelvetCanvas.copy(alpha = 0.72f),
                            0.78f to VelvetCanvas.copy(alpha = 0.18f),
                            1.0f to Color.Transparent,
                        )
                    )
                )
        )
        Box(
            modifier = Modifier
                .fillMaxSize()
                .background(
                    Brush.verticalGradient(
                        colorStops = arrayOf(
                            0.0f to VelvetCanvas.copy(alpha = 0.45f),
                            0.55f to Color.Transparent,
                            0.85f to VelvetCanvas.copy(alpha = 0.85f),
                            1.0f to VelvetCanvas,
                        )
                    )
                )
        )

        // Floating OLED glass top navigation bar
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 48.dp, vertical = 24.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            VelvetBrandWordmark()

            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    modifier = Modifier
                        .clip(RoundedCornerShape(999.dp))
                        .background(VelvetGlass)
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
                        text = "${bridgeMode.label} • 4K HDR",
                        style = MaterialTheme.typography.labelMedium,
                        color = VelvetFg,
                    )
                }

                Surface(
                    onClick = onSearch,
                    shape = ClickableSurfaceDefaults.shape(RoundedCornerShape(999.dp)),
                    colors = ClickableSurfaceDefaults.colors(
                        containerColor = VelvetGlass,
                        focusedContainerColor = VelvetElevated,
                    ),
                    border = ClickableSurfaceDefaults.border(
                        border = Border(BorderStroke(1.dp, VelvetGlassBorder), shape = RoundedCornerShape(999.dp)),
                        focusedBorder = Border(
                            BorderStroke(VelvetFocusBorderWidth, VelvetAccent),
                            shape = RoundedCornerShape(999.dp),
                        ),
                    ),
                ) {
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        modifier = Modifier.padding(horizontal = 16.dp, vertical = 8.dp),
                    ) {
                        Icon(
                            imageVector = Icons.Rounded.Search,
                            contentDescription = "Search",
                            tint = VelvetFg,
                            modifier = Modifier.size(18.dp),
                        )
                        Spacer(Modifier.width(8.dp))
                        Text("Search", style = MaterialTheme.typography.labelLarge, color = VelvetFg)
                    }
                }
            }
        }

        // Hero metadata & CTA block
        Column(
            modifier = Modifier
                .align(Alignment.BottomStart)
                .padding(start = 48.dp, end = 48.dp, bottom = 32.dp)
                .fillMaxWidth(0.58f),
        ) {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                Text(
                    text = if (item.mediaType == "tv") "SERIES" else "FILM",
                    style = MaterialTheme.typography.labelMedium,
                    color = VelvetAccent,
                    modifier = Modifier
                        .clip(RoundedCornerShape(6.dp))
                        .background(VelvetAccent.copy(alpha = 0.16f))
                        .padding(horizontal = 8.dp, vertical = 3.dp),
                )
                item.year?.let {
                    Text(text = it, style = MaterialTheme.typography.labelLarge, color = VelvetMuted)
                }
                if (item.rating > 0.0) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Icon(
                            imageVector = Icons.Rounded.Star,
                            contentDescription = null,
                            tint = VelvetStar,
                            modifier = Modifier.size(16.dp),
                        )
                        Spacer(Modifier.width(4.dp))
                        Text(
                            text = String.format(Locale.US, "%.1f", item.rating),
                            style = MaterialTheme.typography.labelLarge,
                            color = VelvetStar,
                        )
                    }
                }
            }

            Spacer(Modifier.height(10.dp))

            Text(
                text = item.title,
                style = MaterialTheme.typography.displayMedium,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
            )

            Spacer(Modifier.height(10.dp))

            Text(
                text = item.overview,
                style = MaterialTheme.typography.bodyLarge,
                maxLines = 3,
                overflow = TextOverflow.Ellipsis,
            )

            Spacer(Modifier.height(20.dp))

            Row(horizontalArrangement = Arrangement.spacedBy(14.dp)) {
                Button(
                    onClick = onPlay,
                    modifier = Modifier.focusRequester(playFocusRequester),
                    colors = ButtonDefaults.colors(
                        containerColor = VelvetFg,
                        contentColor = VelvetCanvas,
                        focusedContainerColor = VelvetAccent,
                        focusedContentColor = VelvetCanvas,
                    ),
                ) {
                    Icon(Icons.Rounded.PlayArrow, contentDescription = null, modifier = Modifier.size(20.dp))
                    Spacer(Modifier.width(6.dp))
                    Text("Watch 4K HDR", fontWeight = FontWeight.Bold)
                }

                OutlinedButton(
                    onClick = onDetails,
                ) {
                    Icon(Icons.Rounded.Info, contentDescription = null, modifier = Modifier.size(18.dp))
                    Spacer(Modifier.width(6.dp))
                    Text("Streams & Details")
                }
            }
        }
    }
}

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
private fun PosterRail(
    title: String,
    items: List<MediaItem>,
    onItemFocused: (MediaItem) -> Unit,
    onItemClick: (MediaItem) -> Unit,
) {
    Column(modifier = Modifier.fillMaxWidth()) {
        Text(
            text = title,
            style = MaterialTheme.typography.titleLarge,
            color = VelvetFg,
            modifier = Modifier.padding(start = 48.dp, bottom = 14.dp),
        )

        TvLazyRow(
            contentPadding = PaddingValues(horizontal = 48.dp),
            horizontalArrangement = Arrangement.spacedBy(18.dp),
        ) {
            items(items, key = { "${it.mediaType}_${it.id}" }) { media ->
                PosterCard(
                    item = media,
                    onFocused = { onItemFocused(media) },
                    onClick = { onItemClick(media) },
                )
            }
        }
    }
}

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
fun PosterCard(
    item: MediaItem,
    onFocused: () -> Unit = {},
    onClick: () -> Unit,
) {
    var isFocused by remember { mutableStateOf(false) }
    val scale by animateFloatAsState(
        targetValue = if (isFocused) VelvetFocusScale else 1f,
        animationSpec = tween(durationMillis = 200, easing = VelvetGlassEasing),
        label = "posterFocusScale",
    )

    Column(
        modifier = Modifier
            .width(152.dp)
            .scale(scale),
    ) {
        Surface(
            onClick = onClick,
            modifier = Modifier
                .fillMaxWidth()
                .aspectRatio(2f / 3f)
                .onFocusChanged { state ->
                    isFocused = state.isFocused
                    if (state.isFocused) onFocused()
                },
            shape = ClickableSurfaceDefaults.shape(RoundedCornerShape(14.dp)),
            colors = ClickableSurfaceDefaults.colors(
                containerColor = VelvetElevated,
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
            Box(Modifier.fillMaxSize()) {
                AsyncImage(
                    model = item.posterUrl ?: item.backdropUrl,
                    contentDescription = item.title,
                    contentScale = ContentScale.Crop,
                    modifier = Modifier.fillMaxSize(),
                )

                if (item.rating > 0.0) {
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        modifier = Modifier
                            .align(Alignment.TopEnd)
                            .padding(8.dp)
                            .clip(RoundedCornerShape(8.dp))
                            .background(VelvetGlass)
                            .padding(horizontal = 6.dp, vertical = 3.dp),
                    ) {
                        Icon(
                            imageVector = Icons.Rounded.Star,
                            contentDescription = null,
                            tint = VelvetStar,
                            modifier = Modifier.size(12.dp),
                        )
                        Spacer(Modifier.width(3.dp))
                        Text(
                            text = String.format(Locale.US, "%.1f", item.rating),
                            style = MaterialTheme.typography.labelSmall,
                            color = VelvetFg,
                        )
                    }
                }
            }
        }

        Spacer(Modifier.height(8.dp))

        Text(
            text = item.title,
            style = MaterialTheme.typography.labelLarge,
            color = if (isFocused) VelvetFg else VelvetMuted,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
        Text(
            text = listOfNotNull(item.year, if (item.mediaType == "tv") "Series" else "Movie").joinToString(" • "),
            style = MaterialTheme.typography.labelSmall,
            color = VelvetFaint,
            maxLines = 1,
        )
    }
}

@Composable
fun VelvetBrandWordmark() {
    Row(verticalAlignment = Alignment.CenterVertically) {
        Text(
            text = "velvet",
            fontSize = 24.sp,
            fontWeight = FontWeight.ExtraBold,
            letterSpacing = (-0.8).sp,
            color = VelvetFg,
        )
        Spacer(Modifier.width(3.dp))
        Box(
            modifier = Modifier
                .size(7.dp)
                .clip(CircleShape)
                .background(VelvetAccent)
        )
    }
}
