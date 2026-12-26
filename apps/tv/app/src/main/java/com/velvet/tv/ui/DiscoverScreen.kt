package com.velvet.tv.ui

import android.view.KeyEvent
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsFocusedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.tv.foundation.lazy.list.TvLazyColumn
import androidx.tv.foundation.lazy.list.TvLazyRow
import androidx.tv.foundation.lazy.list.itemsIndexed
import androidx.tv.material3.ExperimentalTvMaterial3Api
import androidx.tv.material3.Text
import com.velvet.tv.data.VelvetCoreBridge
import com.velvet.tv.model.MediaItem
import com.velvet.tv.model.TvNavTab
import com.velvet.tv.model.TvProfile
import com.velvet.tv.theme.FocusCornerRadius
import com.velvet.tv.theme.VelvetFg
import com.velvet.tv.theme.VelvetFocusBorderWidth
import com.velvet.tv.theme.VelvetFocusRingSoft
import com.velvet.tv.theme.VelvetPureBlack
import com.velvet.tv.theme.VelvetSecondaryText
import com.velvet.tv.ui.components.VelvetSkeletonHero
import com.velvet.tv.ui.components.VelvetSkeletonRow
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.coroutineScope
import java.util.Locale

private data class DiscoverFilter(
    val label: String,
    val region: String = "all",
    val genreId: Int? = null,
) {
    val cacheKey: String get() = "${region}_${genreId ?: "all"}"
}

private val DiscoverFilters: List<DiscoverFilter> = listOf(
    DiscoverFilter(label = "Featured", region = "all", genreId = null),
    DiscoverFilter(label = "Korean", region = "korean"),
    DiscoverFilter(label = "Japanese", region = "japanese"),
    DiscoverFilter(label = "Asian", region = "asian"),
    DiscoverFilter(label = "Action", genreId = 28),
    DiscoverFilter(label = "Sci-Fi", genreId = 878),
    DiscoverFilter(label = "Drama", genreId = 18),
    DiscoverFilter(label = "Comedy", genreId = 35),
    DiscoverFilter(label = "Thriller", genreId = 53),
    DiscoverFilter(label = "Horror", genreId = 27),
)

private data class CarouselSpec(
    val title: String,
    val genreId: Int?,
    val region: String,
)

private fun carouselSpecsFor(filter: DiscoverFilter): List<CarouselSpec> = when {
    filter.region == "all" && filter.genreId == null -> listOf(
        CarouselSpec("Trending in Korea", null, "korean"),
        CarouselSpec("Japanese Cinema", null, "japanese"),
        CarouselSpec("Asian Picks", null, "asian"),
        CarouselSpec("Action & Adventure", 28, "all"),
        CarouselSpec("Sci-Fi & Fantasy", 878, "all"),
        CarouselSpec("Top Drama", 18, "all"),
        CarouselSpec("Thrillers", 53, "all"),
        CarouselSpec("Comedy", 35, "all"),
        CarouselSpec("Horror & Mystery", 27, "all"),
    )
    filter.genreId == null -> listOf(
        CarouselSpec("Popular ${filter.label}", null, filter.region),
        CarouselSpec("${filter.label} Action", 28, filter.region),
        CarouselSpec("${filter.label} Drama", 18, filter.region),
        CarouselSpec("${filter.label} Thrillers", 53, filter.region),
        CarouselSpec("${filter.label} Sci-Fi & Fantasy", 878, filter.region),
        CarouselSpec("${filter.label} Comedy", 35, filter.region),
    )
    else -> listOf(
        CarouselSpec("Top ${filter.label}", filter.genreId, "all"),
        CarouselSpec("Korean ${filter.label}", filter.genreId, "korean"),
        CarouselSpec("Japanese ${filter.label}", filter.genreId, "japanese"),
        CarouselSpec("Asian ${filter.label}", filter.genreId, "asian"),
    )
}

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
fun DiscoverScreen(
    bridge: VelvetCoreBridge,
    activeProfile: TvProfile? = null,
    onSelectTab: (TvNavTab) -> Unit = {},
    onExpandNav: () -> Unit = {},
    onOpenDetail: (mediaType: String, id: Long) -> Unit,
    onPlayNow: (mediaType: String, id: Long) -> Unit = onOpenDetail,
    onContextMenu: (item: MediaItem, isContinueWatching: Boolean) -> Unit = { _, _ -> },
) {
    var selectedFilterIdx by remember { mutableIntStateOf(0) }
    val activeFilter = DiscoverFilters[selectedFilterIdx]

    var carousels by remember {
        mutableStateOf(TvBrowseFeedCache.discoverByKey[activeFilter.cacheKey].orEmpty())
    }
    var isLoading by remember { mutableStateOf(carousels.isEmpty()) }
    var didInitialFocus by remember { mutableStateOf(false) }
    val heroPlayRequester = remember { FocusRequester() }

    LaunchedEffect(activeFilter.cacheKey) {
        val cached = TvBrowseFeedCache.discoverByKey[activeFilter.cacheKey]
        if (!cached.isNullOrEmpty()) {
            carousels = cached
            isLoading = false
        } else if (carousels.isEmpty()) {
            isLoading = true
        }
        val specs = carouselSpecsFor(activeFilter)
        val built = try {
            coroutineScope {
                specs.map { spec ->
                    async {
                        val items = try {
                            bridge.getDiscoverFeed(genreId = spec.genreId, region = spec.region)
                        } catch (ce: CancellationException) {
                            throw ce
                        } catch (_: Exception) {
                            emptyList()
                        }
                        if (items.isNotEmpty()) spec.title to items else null
                    }
                }.awaitAll().filterNotNull()
            }
        } catch (ce: CancellationException) {
            throw ce
        } catch (_: Exception) {
            emptyList()
        }

        if (built.isNotEmpty()) {
            TvBrowseFeedCache.discoverByKey[activeFilter.cacheKey] = built
            carousels = built
        }
        isLoading = false
    }

    LaunchedEffect(carousels.isNotEmpty()) {
        if (carousels.isNotEmpty() && !didInitialFocus) {
            didInitialFocus = true
            withFrameNanos { }
            runCatching { heroPlayRequester.requestFocus() }
        }
    }

    Box(
        modifier = Modifier
            .fillMaxSize()
            .background(VelvetPureBlack),
    ) {
        when {
            isLoading && carousels.isEmpty() -> {
                Column(
                    modifier = Modifier.fillMaxSize(),
                    verticalArrangement = Arrangement.spacedBy(18.dp),
                ) {
                    VelvetSkeletonHero(height = 296.dp)
                    VelvetSkeletonRow(
                        cardWidth = TvRowCardWidth,
                        cardHeight = TvRowCardHeight,
                        count = 4,
                    )
                }
            }
            else -> {
                val activeHero = remember(carousels) {
                    carousels.firstOrNull()?.second?.firstOrNull()
                }
                val displayRows = remember(carousels, activeHero) {
                    carousels.mapIndexedNotNull { idx, (title, items) ->
                        val cleaned = if (idx == 0) deduplicateHeroItem(items, activeHero) else items
                        if (cleaned.isNotEmpty()) title to cleaned else null
                    }
                }

                TvLazyColumn(
                    modifier = Modifier.fillMaxSize(),
                    contentPadding = PaddingValues(bottom = 36.dp),
                    verticalArrangement = Arrangement.spacedBy(16.dp),
                ) {
                    if (activeHero != null) {
                        item(key = "discover_hero") {
                            CinemaHero(
                                item = activeHero,
                                eyebrow = "DISCOVER · ${activeFilter.label.uppercase(Locale.US)}",
                                playFocusRequester = heroPlayRequester,
                                onPlay = { onPlayNow(activeHero.mediaType, activeHero.id) },
                                onMoreInfo = { onOpenDetail(activeHero.mediaType, activeHero.id) },
                                onExpandNav = onExpandNav,
                                heroHeightDp = 296,
                            )
                        }
                    }

                    // High-contrast monochrome Netflix TV Discover filter bar with right-edge fade
                    item(key = "discover_filter_bar") {
                        Box(modifier = Modifier.fillMaxWidth()) {
                            TvLazyRow(
                                contentPadding = PaddingValues(start = VelvetContentStart, end = 64.dp, top = 2.dp, bottom = 2.dp),
                                horizontalArrangement = Arrangement.spacedBy(8.dp),
                            ) {
                                itemsIndexed(DiscoverFilters, key = { _, f -> f.cacheKey }) { idx, filter ->
                                    val isSelected = idx == selectedFilterIdx
                                    val interaction = remember { MutableInteractionSource() }
                                    val focused by interaction.collectIsFocusedAsState()
                                    val shape = RoundedCornerShape(FocusCornerRadius)
                                    val onSelectFilter = { selectedFilterIdx = idx }

                                    Box(
                                        contentAlignment = Alignment.Center,
                                        modifier = Modifier
                                            .height(34.dp)
                                            .clip(shape)
                                            .background(
                                                when {
                                                    focused -> VelvetFg
                                                    isSelected -> Color(0x30FFFFFF)
                                                    else -> Color(0x18FFFFFF)
                                                },
                                            )
                                            .then(
                                                when {
                                                    focused -> Modifier.border(VelvetFocusBorderWidth, VelvetFg, shape)
                                                    isSelected -> Modifier.border(1.dp, VelvetFocusRingSoft, shape)
                                                    else -> Modifier.border(1.dp, Color(0x1CFFFFFF), shape)
                                                },
                                            )
                                            .then(
                                                if (idx == 0) {
                                                    Modifier.onPreviewKeyEvent { event ->
                                                        val native = event.nativeKeyEvent
                                                        if (native.action == KeyEvent.ACTION_DOWN &&
                                                            native.keyCode == KeyEvent.KEYCODE_DPAD_LEFT
                                                        ) {
                                                            onExpandNav()
                                                            true
                                                        } else {
                                                            false
                                                        }
                                                    }
                                                } else {
                                                    Modifier
                                                },
                                            )
                                            .tvActivateOnOk(onSelectFilter)
                                            .clickable(
                                                interactionSource = interaction,
                                                indication = null,
                                                onClick = onSelectFilter,
                                            )
                                            .padding(horizontal = 15.dp),
                                    ) {
                                        Text(
                                            text = filter.label,
                                            color = when {
                                                focused -> VelvetPureBlack
                                                isSelected -> VelvetFg
                                                else -> VelvetSecondaryText
                                            },
                                            fontSize = 12.5.sp,
                                            fontWeight = if (isSelected || focused) FontWeight.SemiBold else FontWeight.Medium,
                                            maxLines = 1,
                                        )
                                    }
                                }
                            }

                            Box(
                                modifier = Modifier
                                    .align(Alignment.CenterEnd)
                                    .width(52.dp)
                                    .height(38.dp)
                                    .background(
                                        Brush.horizontalGradient(
                                            colorStops = arrayOf(
                                                0.0f to Color.Transparent,
                                                0.68f to VelvetPureBlack.copy(alpha = 0.80f),
                                                1.0f to VelvetPureBlack,
                                            ),
                                        ),
                                    ),
                            )
                        }
                    }

                    itemsIndexed(displayRows, key = { _, pair -> "${activeFilter.cacheKey}_${pair.first}" }) { _, (title, rowItems) ->
                        MediaPosterRail(
                            title = title,
                            items = rowItems,
                            onItemClick = { onOpenDetail(it.mediaType, it.id) },
                            onItemLongClick = { onContextMenu(it, false) },
                            onEdgeLeft = onExpandNav,
                        )
                    }
                }
            }
        }
    }
}
