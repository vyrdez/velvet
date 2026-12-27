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
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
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
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.gestures.LocalBringIntoViewSpec
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed as lazyItemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.runtime.CompositionLocalProvider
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
import kotlinx.coroutines.launch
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

@OptIn(ExperimentalTvMaterial3Api::class, ExperimentalFoundationApi::class)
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

    var feed by remember(activeFilter.cacheKey) {
        mutableStateOf(TvBrowseFeedCache.discoverByKey[activeFilter.cacheKey])
    }
    var isLoading by remember(activeFilter.cacheKey) { mutableStateOf(feed == null) }
    var didInitialFocus by remember { mutableStateOf(false) }
    val heroPlayRequester = remember { FocusRequester() }
    val listState = rememberLazyListState()
    val scope = rememberCoroutineScope()
    val rowsState = remember(activeFilter.cacheKey) { mutableStateListOf<PaginatedRowState>() }
    var heroHasFocus by remember { mutableStateOf(true) }

    LaunchedEffect(heroHasFocus, listState.isScrollInProgress, listState.firstVisibleItemIndex, listState.firstVisibleItemScrollOffset) {
        if (heroHasFocus && !listState.isScrollInProgress &&
            (listState.firstVisibleItemIndex > 0 || listState.firstVisibleItemScrollOffset > 0)
        ) {
            withFrameNanos { }
            listState.animateScrollToItem(0)
        }
    }

    LaunchedEffect(activeFilter.cacheKey) {
        val cached = TvBrowseFeedCache.discoverByKey[activeFilter.cacheKey]
        if (cached != null) {
            feed = cached
            isLoading = false
        } else if (feed == null) {
            isLoading = true
        }
        try {
            val loaded = bridge.getDiscoverRowsFeed(
                genreId = activeFilter.genreId,
                region = activeFilter.region,
            )
            if (loaded.rows.isNotEmpty() || loaded.hero != null) {
                TvBrowseFeedCache.discoverByKey[activeFilter.cacheKey] = loaded
                feed = loaded
            }
        } catch (ce: CancellationException) {
            throw ce
        } catch (_: Exception) {
            // Keep existing cached feed on transient failure.
        }
        isLoading = false
    }

    val heroPool = remember(feed, activeFilter.cacheKey) {
        val f = feed ?: return@remember emptyList()
        val raw = f.heroPool.ifEmpty {
            listOfNotNull(f.hero) + f.rows.take(3).flatMap { it.items.take(4) }
        }
        buildHeroPool(raw, "discover_${activeFilter.cacheKey}")
    }
    val isHeroVisible by remember {
        derivedStateOf {
            listState.firstVisibleItemIndex == 0 && listState.firstVisibleItemScrollOffset < 180
        }
    }
    val (activeHero, heroIndex, heroCount) = rememberHeroCarouselItem(
        pool = heroPool,
        isVisible = isHeroVisible,
    )

    LaunchedEffect(feed, activeFilter.cacheKey) {
        val f = feed ?: return@LaunchedEffect
        if (rowsState.isEmpty()) {
            rowsState.addAll(
                buildInitialPaginatedRows(
                    rows = f.rows,
                    saltPrefix = "discover_${activeFilter.cacheKey}",
                    activeHero = heroPool.firstOrNull() ?: f.hero,
                ),
            )
        }
    }

    LaunchedEffect(feed != null) {
        if (feed != null && !didInitialFocus) {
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
            isLoading && feed == null -> {
                Column(
                    modifier = Modifier.fillMaxSize(),
                    verticalArrangement = Arrangement.spacedBy(18.dp),
                ) {
                    VelvetSkeletonHero(height = 338.dp)
                    VelvetSkeletonRow(
                        cardWidth = TvRowCardWidth,
                        cardHeight = TvRowCardHeight,
                        count = 4,
                    )
                }
            }
            else -> {
                if (activeHero != null) {
                    FullHeroBackdropLayer(
                        item = activeHero,
                        listState = listState,
                    )
                }

                val bringIntoViewSpec = rememberHeroLockedBringIntoViewSpec(lockToTop = heroHasFocus)
                CompositionLocalProvider(LocalBringIntoViewSpec provides bringIntoViewSpec) {
                    LazyColumn(
                        state = listState,
                        modifier = Modifier.fillMaxSize(),
                        contentPadding = PaddingValues(bottom = 36.dp),
                        verticalArrangement = Arrangement.spacedBy(14.dp),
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
                                    heroHeightDp = 338,
                                    carouselIndex = heroIndex,
                                    carouselCount = heroCount,
                                    onHeroFocused = {
                                        heroHasFocus = true
                                        if (listState.firstVisibleItemIndex > 0 || listState.firstVisibleItemScrollOffset > 0) {
                                            scope.launch { listState.animateScrollToItem(0) }
                                        }
                                    },
                                    onHeroFocusLost = { heroHasFocus = false },
                                    logoFallbackLoader = bridge::getMediaLogoUrl,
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

                        lazyItemsIndexed(
                            items = rowsState,
                            key = { idx, row -> "${activeFilter.cacheKey}_${row.sourceKey ?: row.title}_$idx" },
                        ) { rowIdx, row ->
                            MediaPosterRail(
                                title = row.title,
                                items = row.items,
                                isLoadingMore = row.isLoading,
                                onLoadMore = if (!row.sourceKey.isNullOrBlank() && !row.exhausted) {
                                    { applyPaginatedLoadMore(rowsState, rowIdx, bridge, scope) }
                                } else {
                                    null
                                },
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
}
