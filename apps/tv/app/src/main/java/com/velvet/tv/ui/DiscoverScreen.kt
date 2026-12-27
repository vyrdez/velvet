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
import com.velvet.tv.theme.LocalVelvetSurfaceTheme
import com.velvet.tv.theme.VelvetPureBlack
import com.velvet.tv.theme.VelvetSecondaryText
import com.velvet.tv.theme.surfaceCanvasColor
import com.velvet.tv.ui.components.VelvetSkeletonHero
import com.velvet.tv.ui.components.VelvetSkeletonRow
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch
import java.util.Locale

private data class DiscoverFilter(
    val id: String,
    val label: String,
    val region: String = "all",
    val genreId: Int? = null,
    val era: String = "all",
    val mood: String = "all",
)

private val DiscoverRegionFilters = listOf(
    DiscoverFilter("r_all", "All Regions", region = "all"),
    DiscoverFilter("r_kr", "Korean", region = "korean"),
    DiscoverFilter("r_jp", "Japanese", region = "japanese"),
    DiscoverFilter("r_asia", "Asian", region = "asian"),
    DiscoverFilter("r_us", "US", region = "us"),
    DiscoverFilter("r_uk", "UK", region = "uk"),
    DiscoverFilter("r_eu", "Europe", region = "europe"),
    DiscoverFilter("r_in", "India", region = "india"),
    DiscoverFilter("r_latam", "LatAm", region = "latam"),
)

private val DiscoverGenreFilters = listOf(
    DiscoverFilter("g_all", "Featured", genreId = null),
    DiscoverFilter("g_28", "Action", genreId = 28),
    DiscoverFilter("g_878", "Sci-Fi", genreId = 878),
    DiscoverFilter("g_18", "Drama", genreId = 18),
    DiscoverFilter("g_35", "Comedy", genreId = 35),
    DiscoverFilter("g_53", "Thriller", genreId = 53),
    DiscoverFilter("g_27", "Horror", genreId = 27),
    DiscoverFilter("g_14", "Fantasy", genreId = 14),
    DiscoverFilter("g_80", "Crime", genreId = 80),
    DiscoverFilter("g_9648", "Mystery", genreId = 9648),
)

private val DiscoverEraFilters = listOf(
    DiscoverFilter("e_all", "Any Era", era = "all"),
    DiscoverFilter("e_recent", "Recent", era = "recent"),
    DiscoverFilter("e_2020s", "2020s", era = "2020s"),
    DiscoverFilter("e_2010s", "2010s", era = "2010s"),
    DiscoverFilter("e_2000s", "2000s", era = "2000s"),
    DiscoverFilter("e_90s", "90s", era = "90s"),
    DiscoverFilter("e_classics", "Classics", era = "classics"),
)

private val DiscoverMoodFilters = listOf(
    DiscoverFilter("m_all", "Any Mood", mood = "all"),
    DiscoverFilter("m_gems", "Hidden Gems", mood = "hidden_gems"),
    DiscoverFilter("m_awards", "Award Winners", mood = "award_winners"),
    DiscoverFilter("m_feelgood", "Feel-Good", mood = "feel_good"),
    DiscoverFilter("m_dark", "Dark", mood = "dark"),
    DiscoverFilter("m_mind", "Mind-Bending", mood = "mind_bending"),
    DiscoverFilter("m_binge", "Binge-Worthy", mood = "binge_worthy"),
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
    sidebarOpen: Boolean = false,
    showTop10Row: Boolean = true,
    showImdbBadge: Boolean = true,
) {
    val strings = LocalTvStrings.current
    var selectedGenreIdx by remember { mutableIntStateOf(0) }
    var selectedRegionIdx by remember { mutableIntStateOf(0) }
    var selectedEraIdx by remember { mutableIntStateOf(0) }
    var selectedMoodIdx by remember { mutableIntStateOf(0) }

    val activeGenre = DiscoverGenreFilters[selectedGenreIdx]
    val activeRegion = DiscoverRegionFilters[selectedRegionIdx]
    val activeEra = DiscoverEraFilters[selectedEraIdx]
    val activeMood = DiscoverMoodFilters[selectedMoodIdx]
    val cacheKey = "${activeRegion.region}_${activeGenre.genreId ?: "all"}_${activeEra.era}_${activeMood.mood}"
    val eyebrowLabel = remember(activeGenre, activeRegion, activeEra, activeMood) {
        buildList {
            if (activeRegion.region != "all") add(activeRegion.label)
            if (activeGenre.genreId != null) add(activeGenre.label)
            if (activeEra.era != "all") add(activeEra.label)
            if (activeMood.mood != "all") add(activeMood.label)
        }.ifEmpty { listOf("FEATURED") }.joinToString(" · ").uppercase(Locale.US)
    }

    var feed by remember(cacheKey) {
        mutableStateOf(TvBrowseFeedCache.discoverByKey[cacheKey])
    }
    var isLoading by remember(cacheKey) { mutableStateOf(feed == null) }
    var didInitialFocus by remember { mutableStateOf(false) }
    val heroPlayRequester = remember { FocusRequester() }
    val listState = rememberLazyListState()
    val scope = rememberCoroutineScope()
    val rowsState = remember(cacheKey) { mutableStateListOf<PaginatedRowState>() }
    val heroHasFocusState = remember { mutableStateOf(true) }
    var heroHasFocus by heroHasFocusState
    var heroPlayFocused by remember { mutableStateOf(false) }

    LaunchedEffect(heroHasFocus, listState.isScrollInProgress, listState.firstVisibleItemIndex, listState.firstVisibleItemScrollOffset) {
        if (heroHasFocus && !listState.isScrollInProgress &&
            (listState.firstVisibleItemIndex > 0 || listState.firstVisibleItemScrollOffset > 0)
        ) {
            listState.scrollToItem(0, 0)
            withFrameNanos { }
            if (heroHasFocusState.value) {
                listState.scrollToItem(0, 0)
            }
        }
    }

    LaunchedEffect(cacheKey) {
        val cached = TvBrowseFeedCache.discoverByKey[cacheKey]
        if (cached != null) {
            feed = cached
            isLoading = false
        } else if (feed == null) {
            isLoading = true
        }
        try {
            val loaded = bridge.getDiscoverRowsFeed(
                genreId = activeGenre.genreId,
                region = activeRegion.region,
                era = activeEra.era,
                mood = activeMood.mood,
            )
            if (loaded.rows.isNotEmpty() || loaded.hero != null) {
                TvBrowseFeedCache.discoverByKey[cacheKey] = loaded
                feed = loaded
            }
        } catch (ce: CancellationException) {
            throw ce
        } catch (_: Exception) {
            // Keep existing cached feed on transient failure.
        }
        isLoading = false
    }

    val heroPool = remember(feed, cacheKey) {
        val f = feed ?: return@remember emptyList()
        val raw = f.heroPool.ifEmpty {
            listOfNotNull(f.hero) + f.rows.take(3).flatMap { it.items.take(4) }
        }
        buildHeroPool(raw, "discover_$cacheKey")
    }
    val isHeroVisible by remember {
        derivedStateOf {
            listState.firstVisibleItemIndex == 0 && listState.firstVisibleItemScrollOffset < 180
        }
    }
    val (activeHero, heroIndex, heroCount) = rememberHeroCarouselItem(
        pool = heroPool,
        isVisible = isHeroVisible && !heroHasFocus && !sidebarOpen,
    )

    HeroDwellPreloadEffect(bridge = bridge, hero = activeHero, playFocused = heroPlayFocused)

    LaunchedEffect(feed, cacheKey, showTop10Row) {
        val f = feed ?: return@LaunchedEffect
        rowsState.clear()
        rowsState.addAll(
            buildInitialPaginatedRows(
                rows = f.rows,
                saltPrefix = "discover_$cacheKey",
                activeHero = heroPool.firstOrNull() ?: f.hero,
                showTop10Row = showTop10Row,
            ),
        )
    }

    LaunchedEffect(feed != null) {
        if (feed != null && !didInitialFocus) {
            didInitialFocus = true
            withFrameNanos { }
            runCatching { heroPlayRequester.requestFocus() }
        }
    }

    val canvasColor = surfaceCanvasColor(LocalVelvetSurfaceTheme.current)
    Box(
        modifier = Modifier
            .fillMaxSize()
            .background(canvasColor),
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

                val bringIntoViewSpec = rememberHeroLockedBringIntoViewSpec(
                    isLockedToTop = { heroHasFocusState.value },
                )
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
                                    eyebrow = "${strings.navDiscover.uppercase(Locale.US)} · $eyebrowLabel",
                                    playFocusRequester = heroPlayRequester,
                                    onPlay = { onPlayNow(activeHero.mediaType, activeHero.id) },
                                    onMoreInfo = { onOpenDetail(activeHero.mediaType, activeHero.id) },
                                    onExpandNav = onExpandNav,
                                    heroHeightDp = 338,
                                    carouselIndex = heroIndex,
                                    carouselCount = heroCount,
                                    showImdbBadge = showImdbBadge,
                                    onHeroFocused = {
                                        heroHasFocusState.value = true
                                        snapListToTop(scope, listState) { heroHasFocusState.value }
                                    },
                                    onHeroFocusLost = { heroHasFocusState.value = false },
                                    onPlayFocusChanged = { heroPlayFocused = it },
                                    logoFallbackLoader = bridge::getMediaLogoUrl,
                                )
                            }
                        }

                        // Multi-dimensional Discover filter strips: Genre, Region, Era, Mood
                        item(key = "discover_filter_bar") {
                            Column(
                                modifier = Modifier.fillMaxWidth(),
                                verticalArrangement = Arrangement.spacedBy(6.dp),
                            ) {
                                DiscoverFilterChipStrip(
                                    items = DiscoverGenreFilters,
                                    selectedIdx = selectedGenreIdx,
                                    onSelect = { selectedGenreIdx = it },
                                    onExpandNav = onExpandNav,
                                )
                                DiscoverFilterChipStrip(
                                    items = DiscoverRegionFilters,
                                    selectedIdx = selectedRegionIdx,
                                    onSelect = { selectedRegionIdx = it },
                                    onExpandNav = onExpandNav,
                                )
                                DiscoverFilterChipStrip(
                                    items = DiscoverEraFilters + DiscoverMoodFilters.drop(1),
                                    selectedIdx = if (selectedMoodIdx > 0) DiscoverEraFilters.size + (selectedMoodIdx - 1) else selectedEraIdx,
                                    onSelect = { idx ->
                                        if (idx < DiscoverEraFilters.size) {
                                            selectedEraIdx = idx
                                            if (idx == 0) selectedMoodIdx = 0
                                        } else {
                                            val moodIdx = idx - DiscoverEraFilters.size + 1
                                            selectedMoodIdx = if (selectedMoodIdx == moodIdx) 0 else moodIdx
                                        }
                                    },
                                    secondarySelectedIdx = if (selectedMoodIdx > 0 && selectedEraIdx > 0) selectedEraIdx else -1,
                                    onExpandNav = onExpandNav,
                                )
                            }
                        }

                        lazyItemsIndexed(
                            items = rowsState,
                            key = { idx, row -> "${cacheKey}_${row.sourceKey ?: row.title}_$idx" },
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

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
private fun DiscoverFilterChipStrip(
    items: List<DiscoverFilter>,
    selectedIdx: Int,
    onSelect: (Int) -> Unit,
    onExpandNav: () -> Unit,
    secondarySelectedIdx: Int = -1,
) {
    val canvasColor = surfaceCanvasColor(LocalVelvetSurfaceTheme.current)
    Box(modifier = Modifier.fillMaxWidth()) {
        TvLazyRow(
            contentPadding = PaddingValues(start = VelvetContentStart, end = 64.dp, top = 4.dp, bottom = 4.dp),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            itemsIndexed(items, key = { _, f -> f.id }) { idx, filter ->
                val isSelected = idx == selectedIdx || idx == secondarySelectedIdx
                val interaction = remember { MutableInteractionSource() }
                val focused by interaction.collectIsFocusedAsState()
                val shape = RoundedCornerShape(FocusCornerRadius)
                val onSelectFilter = { onSelect(idx) }

                Box(
                    contentAlignment = Alignment.Center,
                    modifier = Modifier
                        .height(32.dp)
                        .clip(shape)
                        .background(
                            when {
                                focused -> VelvetFg
                                isSelected -> Color(0x30FFFFFF)
                                else -> Color(0x16FFFFFF)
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
                        .padding(horizontal = 14.dp),
                ) {
                    Text(
                        text = filter.label,
                        color = when {
                            focused -> VelvetPureBlack
                            isSelected -> VelvetFg
                            else -> VelvetSecondaryText
                        },
                        fontSize = 12.sp,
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
                            0.68f to canvasColor.copy(alpha = 0.80f),
                            1.0f to canvasColor,
                        ),
                    ),
                ),
        )
    }
}
