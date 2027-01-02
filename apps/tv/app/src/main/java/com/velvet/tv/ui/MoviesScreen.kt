package com.velvet.tv.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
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
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.gestures.LocalBringIntoViewSpec
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.runtime.CompositionLocalProvider
import androidx.tv.material3.ExperimentalTvMaterial3Api
import androidx.tv.material3.Text
import com.velvet.tv.data.VelvetCoreBridge
import com.velvet.tv.model.MediaItem
import com.velvet.tv.model.TvNavTab
import com.velvet.tv.model.TvProfile
import com.velvet.tv.theme.LocalVelvetSurfaceTheme
import com.velvet.tv.theme.TvSafeMarginX
import com.velvet.tv.theme.VelvetMuted
import com.velvet.tv.theme.surfaceCanvasColor
import com.velvet.tv.ui.components.RegisterPrimaryContentFocus
import com.velvet.tv.ui.components.VelvetSkeletonHero
import com.velvet.tv.ui.components.VelvetSkeletonRow
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch

@OptIn(ExperimentalTvMaterial3Api::class, ExperimentalFoundationApi::class)
@Composable
fun MoviesScreen(
    bridge: VelvetCoreBridge,
    activeProfile: TvProfile? = null,
    onSelectTab: (TvNavTab) -> Unit = {},
    onExpandNav: () -> Unit = {},
    onOpenDetail: (mediaType: String, id: Long) -> Unit,
    onPlayNow: (mediaType: String, id: Long) -> Unit = onOpenDetail,
    onContextMenu: (item: MediaItem, isContinueWatching: Boolean) -> Unit = { _, _ -> },
    sidebarOpen: Boolean = false,
    hasModalOverlay: Boolean = false,
    showTop10Row: Boolean = true,
    showImdbBadge: Boolean = true,
) {
    var feed by remember { mutableStateOf(TvBrowseFeedCache.moviesFeed) }
    var isLoading by remember { mutableStateOf(TvBrowseFeedCache.moviesFeed == null) }
    var errorMessage by remember { mutableStateOf<String?>(null) }
    val heroPlayRequester = remember { FocusRequester() }
    val listState = rememberLazyListState()
    val scope = rememberCoroutineScope()
    val rowsState = remember { mutableStateListOf<PaginatedRowState>() }
    val heroHasFocusState = remember { mutableStateOf(true) }
    var heroHasFocus by heroHasFocusState
    var heroPlayFocused by remember { mutableStateOf(false) }
    var heroInteractionTick by remember { mutableIntStateOf(0) }
    var didInitialFocus by remember { mutableStateOf(false) }

    RegisterPrimaryContentFocus(heroPlayRequester)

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

    LaunchedEffect(Unit) {
        if (feed == null) isLoading = true
        errorMessage = null
        try {
            val loaded = bridge.getMoviesFeed()
            TvBrowseFeedCache.moviesFeed = loaded
            feed = loaded
        } catch (ce: CancellationException) {
            throw ce
        } catch (err: Exception) {
            if (feed == null) {
                errorMessage = err.message ?: "Failed to load Movies"
            }
        } finally {
            isLoading = false
        }
    }

    val heroPool = remember(feed) {
        val f = feed ?: return@remember emptyList()
        val raw = f.heroPool.ifEmpty {
            listOfNotNull(f.hero) + f.rows.take(3).flatMap { it.items.take(4) }
        }
        buildHeroPool(raw, "movies")
    }
    val isHeroVisible by remember {
        derivedStateOf {
            listState.firstVisibleItemIndex == 0 && listState.firstVisibleItemScrollOffset < 180
        }
    }
    val (activeHero, heroIndex, heroCount) = rememberHeroCarouselItem(
        pool = heroPool,
        isVisible = isHeroVisible && !sidebarOpen && !hasModalOverlay,
        interactionResetTick = heroInteractionTick,
    )

    HeroDwellPreloadEffect(bridge = bridge, hero = activeHero, playFocused = heroPlayFocused)

    LaunchedEffect(feed, showTop10Row) {
        val f = feed ?: return@LaunchedEffect
        rowsState.clear()
        rowsState.addAll(
            buildInitialPaginatedRows(
                rows = f.rows,
                saltPrefix = "movies",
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
                    VelvetSkeletonHero(height = 368.dp, startPadding = VelvetFullBleedStart)
                    VelvetSkeletonRow(
                        cardWidth = TvRowCardWidth,
                        cardHeight = TvRowCardHeight,
                        count = 4,
                        startPadding = VelvetFullBleedStart,
                    )
                }
            }
            errorMessage != null && feed == null -> {
                Box(
                    Modifier
                        .fillMaxSize()
                        .padding(start = VelvetFullBleedStart, end = TvSafeMarginX),
                    contentAlignment = Alignment.Center,
                ) {
                    Text(errorMessage.orEmpty(), color = VelvetMuted, fontSize = 14.sp)
                }
            }
            feed != null -> {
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
                        verticalArrangement = Arrangement.spacedBy(16.dp),
                    ) {
                        if (activeHero != null) {
                            item(key = "movies_hero") {
                                CinemaHero(
                                    item = activeHero,
                                    eyebrow = "FILM",
                                    playFocusRequester = heroPlayRequester,
                                    onPlay = { onPlayNow(activeHero.mediaType, activeHero.id) },
                                    onMoreInfo = { onOpenDetail(activeHero.mediaType, activeHero.id) },
                                    onExpandNav = onExpandNav,
                                    heroHeightDp = 368,
                                    carouselIndex = heroIndex,
                                    carouselCount = heroCount,
                                    showImdbBadge = showImdbBadge,
                                    onHeroFocused = {
                                        heroHasFocusState.value = true
                                        heroInteractionTick++
                                        snapListToTop(scope, listState) { heroHasFocusState.value }
                                    },
                                    onHeroFocusLost = { heroHasFocusState.value = false },
                                    onPlayFocusChanged = { heroPlayFocused = it },
                                    logoFallbackLoader = bridge::getMediaLogoUrl,
                                )
                            }
                        }

                        itemsIndexed(
                            items = rowsState,
                            key = { idx, row -> "movies_${row.sourceKey ?: row.title}_$idx" },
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
