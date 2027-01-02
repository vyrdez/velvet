package com.velvet.tv.ui

import android.os.SystemClock
import android.view.KeyEvent
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.LocalBringIntoViewSpec
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsFocusedAsState
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableLongStateOf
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
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.tv.material3.ExperimentalTvMaterial3Api
import androidx.tv.material3.Text
import com.velvet.tv.data.VelvetCoreBridge
import com.velvet.tv.model.MediaItem
import com.velvet.tv.model.TvNavTab
import com.velvet.tv.model.TvProfile
import com.velvet.tv.theme.FocusCornerRadius
import com.velvet.tv.theme.LocalVelvetReduceMotion
import com.velvet.tv.theme.LocalVelvetSurfaceTheme
import com.velvet.tv.theme.TvSafeMarginX
import com.velvet.tv.theme.TvSafeMarginY
import com.velvet.tv.theme.VelvetEaseOut
import com.velvet.tv.theme.VelvetFg
import com.velvet.tv.theme.VelvetFocusBorderWidth
import com.velvet.tv.theme.VelvetFocusDurationMs
import com.velvet.tv.theme.VelvetFocusScale
import com.velvet.tv.theme.VelvetPureBlack
import com.velvet.tv.theme.surfaceCanvasColor
import com.velvet.tv.ui.components.RegisterPrimaryContentFocus
import com.velvet.tv.ui.components.VelvetPickerOption
import com.velvet.tv.ui.components.VelvetPickerTriggerPill
import com.velvet.tv.ui.components.VelvetSkeletonHero
import com.velvet.tv.ui.components.VelvetSkeletonRow
import com.velvet.tv.ui.components.VelvetTvPickerModal
import com.velvet.tv.ui.components.velvetBlockFocusWhen
import kotlinx.coroutines.CancellationException
import java.util.Locale

private const val DISCOVER_MODAL_DEBOUNCE_MS = 380L

private data class DiscoverMoodEra(
    val era: String = "all",
    val mood: String = "all",
) {
    val isDefault: Boolean get() = era == "all" && mood == "all"
}

private val DefaultMoodEra = DiscoverMoodEra()

private val DiscoverGenreOptions: List<VelvetPickerOption<Int?>> = listOf(
    VelvetPickerOption(value = null, label = "All Genres"),
    VelvetPickerOption(value = 28, label = "Action"),
    VelvetPickerOption(value = 878, label = "Sci-Fi"),
    VelvetPickerOption(value = 18, label = "Drama"),
    VelvetPickerOption(value = 35, label = "Comedy"),
    VelvetPickerOption(value = 53, label = "Thriller"),
    VelvetPickerOption(value = 27, label = "Horror"),
    VelvetPickerOption(value = 14, label = "Fantasy"),
    VelvetPickerOption(value = 80, label = "Crime"),
    VelvetPickerOption(value = 9648, label = "Mystery"),
    VelvetPickerOption(value = 16, label = "Animation"),
    VelvetPickerOption(value = 99, label = "Documentary"),
)

private val DiscoverRegionOptions: List<VelvetPickerOption<String>> = listOf(
    VelvetPickerOption(value = "all", label = "All Regions"),
    VelvetPickerOption(value = "korean", label = "Korean"),
    VelvetPickerOption(value = "japanese", label = "Japanese"),
    VelvetPickerOption(value = "asian", label = "Asian"),
    VelvetPickerOption(value = "us", label = "US"),
    VelvetPickerOption(value = "uk", label = "UK"),
    VelvetPickerOption(value = "europe", label = "Europe"),
    VelvetPickerOption(value = "india", label = "India"),
    VelvetPickerOption(value = "latam", label = "LatAm"),
)

private val DiscoverMoodEraOptions: List<VelvetPickerOption<DiscoverMoodEra>> = listOf(
    VelvetPickerOption(value = DefaultMoodEra, label = "All"),
    VelvetPickerOption(value = DiscoverMoodEra(era = "recent"), label = "Recent"),
    VelvetPickerOption(value = DiscoverMoodEra(era = "2020s"), label = "2020s"),
    VelvetPickerOption(value = DiscoverMoodEra(era = "2010s"), label = "2010s"),
    VelvetPickerOption(value = DiscoverMoodEra(era = "2000s"), label = "2000s"),
    VelvetPickerOption(value = DiscoverMoodEra(era = "90s"), label = "90s"),
    VelvetPickerOption(value = DiscoverMoodEra(era = "classics"), label = "Classics"),
    VelvetPickerOption(value = DiscoverMoodEra(mood = "hidden_gems"), label = "Hidden Gems"),
    VelvetPickerOption(value = DiscoverMoodEra(mood = "award_winners"), label = "Award Winners"),
    VelvetPickerOption(value = DiscoverMoodEra(mood = "feel_good"), label = "Feel-Good"),
    VelvetPickerOption(value = DiscoverMoodEra(mood = "dark"), label = "Dark"),
    VelvetPickerOption(value = DiscoverMoodEra(mood = "mind_bending"), label = "Mind-Bending"),
    VelvetPickerOption(value = DiscoverMoodEra(mood = "binge_worthy"), label = "Binge-Worthy"),
)

private fun isDiscoverSelectKey(keyCode: Int): Boolean =
    keyCode == KeyEvent.KEYCODE_DPAD_CENTER ||
        keyCode == KeyEvent.KEYCODE_ENTER ||
        keyCode == KeyEvent.KEYCODE_NUMPAD_ENTER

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
    hasModalOverlay: Boolean = false,
    showTop10Row: Boolean = true,
    showImdbBadge: Boolean = true,
) {
    val strings = LocalTvStrings.current
    var heroResetTick by remember { mutableIntStateOf(0) }
    var selectedGenreId by remember { mutableStateOf<Int?>(null) }
    var selectedRegion by remember { mutableStateOf("all") }
    var selectedMoodEra by remember { mutableStateOf(DefaultMoodEra) }

    var showGenreModal by remember { mutableStateOf(false) }
    var showRegionModal by remember { mutableStateOf(false) }
    var showMoodEraModal by remember { mutableStateOf(false) }
    var modalOpenedAtMs by remember { mutableLongStateOf(0L) }
    var sawModalOkDown by remember { mutableStateOf(false) }

    val activeGenreLabel = remember(selectedGenreId) {
        DiscoverGenreOptions.firstOrNull { it.value == selectedGenreId }?.label
    }
    val activeRegionLabel = remember(selectedRegion) {
        DiscoverRegionOptions.firstOrNull { it.value == selectedRegion }?.label
    }
    val activeMoodEraLabel = remember(selectedMoodEra) {
        DiscoverMoodEraOptions.firstOrNull { it.value == selectedMoodEra }?.label
    }
    val hasActiveFilters = selectedGenreId != null || selectedRegion != "all" || !selectedMoodEra.isDefault

    val cacheKey = "${selectedRegion}_${selectedGenreId ?: "all"}_${selectedMoodEra.era}_${selectedMoodEra.mood}"
    val eyebrowLabel = remember(selectedGenreId, selectedRegion, selectedMoodEra, activeGenreLabel, activeRegionLabel, activeMoodEraLabel) {
        buildList {
            if (selectedRegion != "all" && activeRegionLabel != null) add(activeRegionLabel)
            if (selectedGenreId != null && activeGenreLabel != null) add(activeGenreLabel)
            if (!selectedMoodEra.isDefault && activeMoodEraLabel != null) add(activeMoodEraLabel)
        }.ifEmpty { listOf("FEATURED") }.joinToString(" · ").uppercase(Locale.US)
    }

    var feed by remember(cacheKey) {
        mutableStateOf(TvBrowseFeedCache.discoverByKey[cacheKey])
    }
    var isLoading by remember(cacheKey) { mutableStateOf(feed == null) }
    var didInitialFocus by remember { mutableStateOf(false) }

    val heroPlayRequester = remember { FocusRequester() }
    val genreTriggerRequester = remember { FocusRequester() }
    val regionTriggerRequester = remember { FocusRequester() }
    val moodEraTriggerRequester = remember { FocusRequester() }
    val resetTriggerRequester = remember { FocusRequester() }

    val listState = rememberLazyListState()
    val scope = rememberCoroutineScope()
    val rowsState = remember(cacheKey) { mutableStateListOf<PaginatedRowState>() }
    val heroHasFocusState = remember { mutableStateOf(true) }
    val filterBarHasFocusState = remember { mutableStateOf(false) }
    var heroHasFocus by heroHasFocusState
    var filterBarHasFocus by filterBarHasFocusState
    var heroPlayFocused by remember { mutableStateOf(false) }
    val topSectionHasFocus = heroHasFocus || filterBarHasFocus
    val anyModalOpen = showGenreModal || showRegionModal || showMoodEraModal

    LaunchedEffect(topSectionHasFocus, listState.isScrollInProgress, listState.firstVisibleItemIndex, listState.firstVisibleItemScrollOffset) {
        if (topSectionHasFocus && !listState.isScrollInProgress &&
            (listState.firstVisibleItemIndex > 0 || listState.firstVisibleItemScrollOffset > 0)
        ) {
            listState.scrollToItem(0, 0)
            withFrameNanos { }
            if (heroHasFocusState.value || filterBarHasFocusState.value) {
                listState.scrollToItem(0, 0)
            }
        }
    }

    val openGenreModal = {
        modalOpenedAtMs = SystemClock.uptimeMillis()
        sawModalOkDown = false
        showGenreModal = true
    }
    val openRegionModal = {
        modalOpenedAtMs = SystemClock.uptimeMillis()
        sawModalOkDown = false
        showRegionModal = true
    }
    val openMoodEraModal = {
        modalOpenedAtMs = SystemClock.uptimeMillis()
        sawModalOkDown = false
        showMoodEraModal = true
    }
    val isPastModalDebounce: () -> Boolean = {
        SystemClock.uptimeMillis() - modalOpenedAtMs >= DISCOVER_MODAL_DEBOUNCE_MS
    }
    val resetFilters = {
        selectedGenreId = null
        selectedRegion = "all"
        selectedMoodEra = DefaultMoodEra
        runCatching { genreTriggerRequester.requestFocus() }
        Unit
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
                genreId = selectedGenreId,
                region = selectedRegion,
                era = selectedMoodEra.era,
                mood = selectedMoodEra.mood,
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
        isVisible = isHeroVisible && !sidebarOpen && !hasModalOverlay && !anyModalOpen,
        interactionResetTick = heroResetTick,
    )

    RegisterPrimaryContentFocus(if (activeHero != null) heroPlayRequester else genreTriggerRequester)

    HeroDwellPreloadEffect(bridge = bridge, hero = activeHero, playFocused = heroPlayFocused && !anyModalOpen)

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

    val floatingFilterBar: @Composable (Modifier) -> Unit = { barModifier ->
        Row(
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            modifier = barModifier
                .fillMaxWidth()
                .onFocusChanged { state ->
                    filterBarHasFocusState.value = state.hasFocus
                    if (state.hasFocus) {
                        snapListToTop(scope, listState) {
                            heroHasFocusState.value || filterBarHasFocusState.value
                        }
                    }
                }
                .background(
                    Brush.verticalGradient(
                        colorStops = arrayOf(
                            0.0f to Color(0x66000000),
                            0.75f to Color(0x1F000000),
                            1.0f to Color.Transparent,
                        ),
                    ),
                )
                .padding(
                    start = VelvetFullBleedStart,
                    end = TvSafeMarginX,
                    top = TvSafeMarginY,
                    bottom = 12.dp,
                ),
        ) {
            VelvetPickerTriggerPill(
                prefix = "Genre:",
                value = if (selectedGenreId == null) strings.filterAll else activeGenreLabel ?: strings.filterAll,
                isExpanded = showGenreModal,
                active = selectedGenreId != null,
                modifier = Modifier
                    .focusRequester(genreTriggerRequester)
                    .onFocusChanged { state ->
                        if (state.isFocused) {
                            filterBarHasFocusState.value = true
                            snapListToTop(scope, listState) {
                                heroHasFocusState.value || filterBarHasFocusState.value
                            }
                        }
                    }
                    .clampDpadUp()
                    .onPreviewKeyEvent { event ->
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
                    .focusProperties {
                        if (activeHero != null) down = heroPlayRequester
                        right = regionTriggerRequester
                    },
                onClick = openGenreModal,
            )

            VelvetPickerTriggerPill(
                prefix = "Region:",
                value = if (selectedRegion == "all") strings.filterAll else activeRegionLabel ?: strings.filterAll,
                isExpanded = showRegionModal,
                active = selectedRegion != "all",
                modifier = Modifier
                    .focusRequester(regionTriggerRequester)
                    .onFocusChanged { state ->
                        if (state.isFocused) {
                            filterBarHasFocusState.value = true
                            snapListToTop(scope, listState) {
                                heroHasFocusState.value || filterBarHasFocusState.value
                            }
                        }
                    }
                    .clampDpadUp()
                    .focusProperties {
                        if (activeHero != null) down = heroPlayRequester
                        left = genreTriggerRequester
                        right = moodEraTriggerRequester
                    },
                onClick = openRegionModal,
            )

            VelvetPickerTriggerPill(
                prefix = "Mood & Era:",
                value = if (selectedMoodEra.isDefault) strings.filterAll else activeMoodEraLabel ?: strings.filterAll,
                isExpanded = showMoodEraModal,
                active = !selectedMoodEra.isDefault,
                modifier = Modifier
                    .focusRequester(moodEraTriggerRequester)
                    .onFocusChanged { state ->
                        if (state.isFocused) {
                            filterBarHasFocusState.value = true
                            snapListToTop(scope, listState) {
                                heroHasFocusState.value || filterBarHasFocusState.value
                            }
                        }
                    }
                    .clampDpadUp()
                    .focusProperties {
                        if (activeHero != null) down = heroPlayRequester
                        left = regionTriggerRequester
                        if (hasActiveFilters) right = resetTriggerRequester
                    },
                onClick = openMoodEraModal,
            )

            if (hasActiveFilters) {
                DiscoverResetPill(
                    label = strings.filterReset,
                    onClick = resetFilters,
                    modifier = Modifier
                        .focusRequester(resetTriggerRequester)
                        .onFocusChanged { state ->
                            if (state.isFocused) {
                                filterBarHasFocusState.value = true
                                snapListToTop(scope, listState) {
                                    heroHasFocusState.value || filterBarHasFocusState.value
                                }
                            }
                        }
                        .clampDpadUp()
                        .focusProperties {
                            if (activeHero != null) down = heroPlayRequester
                            left = moodEraTriggerRequester
                        },
                )
            }
        }
    }

    val canvasColor = surfaceCanvasColor(LocalVelvetSurfaceTheme.current)
    Box(
        modifier = Modifier
            .fillMaxSize()
            .background(canvasColor),
    ) {
        Box(
            modifier = Modifier
                .fillMaxSize()
                .velvetBlockFocusWhen(anyModalOpen),
        ) {
            when {
                isLoading && feed == null -> {
                    Column(
                        modifier = Modifier.fillMaxSize(),
                        verticalArrangement = Arrangement.spacedBy(16.dp),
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
                else -> {
                    if (activeHero != null) {
                        FullHeroBackdropLayer(
                            item = activeHero,
                            listState = listState,
                        )
                    }

                    val bringIntoViewSpec = rememberHeroLockedBringIntoViewSpec(
                        isLockedToTop = { heroHasFocusState.value || filterBarHasFocusState.value },
                    )
                    CompositionLocalProvider(LocalBringIntoViewSpec provides bringIntoViewSpec) {
                        LazyColumn(
                            state = listState,
                            modifier = Modifier.fillMaxSize(),
                            contentPadding = PaddingValues(bottom = 36.dp),
                            verticalArrangement = Arrangement.spacedBy(16.dp),
                        ) {
                            if (activeHero != null) {
                                item(key = "discover_hero") {
                                    Box(modifier = Modifier.fillMaxWidth()) {
                                        CinemaHero(
                                            item = activeHero,
                                            eyebrow = "${strings.navDiscover.uppercase(Locale.US)} · $eyebrowLabel",
                                            playFocusRequester = heroPlayRequester,
                                            onPlay = { onPlayNow(activeHero.mediaType, activeHero.id) },
                                            onMoreInfo = { onOpenDetail(activeHero.mediaType, activeHero.id) },
                                            onExpandNav = onExpandNav,
                                            heroHeightDp = 368,
                                            topContentPaddingDp = 56,
                                            upFocusRequester = genreTriggerRequester,
                                            carouselIndex = heroIndex,
                                            carouselCount = heroCount,
                                            showImdbBadge = showImdbBadge,
                                            onHeroFocused = {
                                                heroHasFocusState.value = true
                                                heroResetTick++
                                                snapListToTop(scope, listState) {
                                                    heroHasFocusState.value || filterBarHasFocusState.value
                                                }
                                            },
                                            onHeroFocusLost = { heroHasFocusState.value = false },
                                            onPlayFocusChanged = {
                                                heroPlayFocused = it
                                                if (it) heroResetTick++
                                            },
                                            logoFallbackLoader = bridge::getMediaLogoUrl,
                                        )

                                        // Floating transparent filter bar anchored inside the hero slot so it NEVER overlaps
                                        // the eyebrow/logo and has zero solid black slab behind it.
                                        floatingFilterBar(Modifier.align(Alignment.TopStart))
                                    }
                                }
                            } else {
                                item(key = "discover_filter_bar") {
                                    floatingFilterBar(Modifier)
                                }
                            }

                            itemsIndexed(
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

        // Debounce wrapper blocks stray OK/Enter/Back release events from immediately dismissing newly opened modal.
        val modalKeyGuard = Modifier.onPreviewKeyEvent { event ->
            val native = event.nativeKeyEvent
            val code = native.keyCode
            val isDismissOrSelect = isDiscoverSelectKey(code) ||
                code == KeyEvent.KEYCODE_BACK ||
                code == KeyEvent.KEYCODE_DEL ||
                code == KeyEvent.KEYCODE_ESCAPE
            if (!isDismissOrSelect) return@onPreviewKeyEvent false

            if (!isPastModalDebounce()) {
                return@onPreviewKeyEvent true
            }
            if (isDiscoverSelectKey(code)) {
                when (native.action) {
                    KeyEvent.ACTION_DOWN -> {
                        sawModalOkDown = true
                        false
                    }
                    KeyEvent.ACTION_UP -> {
                        if (!sawModalOkDown) true
                        else {
                            sawModalOkDown = false
                            false
                        }
                    }
                    else -> false
                }
            } else {
                false
            }
        }

        VelvetTvPickerModal(
            visible = showGenreModal,
            title = "Genre",
            subtitle = "Filter catalog by genre",
            options = DiscoverGenreOptions,
            selectedValue = selectedGenreId,
            onSelect = { if (isPastModalDebounce()) selectedGenreId = it },
            onDismiss = { if (isPastModalDebounce()) showGenreModal = false },
            restoreFocusRequester = genreTriggerRequester,
            modifier = modalKeyGuard,
        )

        VelvetTvPickerModal(
            visible = showRegionModal,
            title = "Region",
            subtitle = "Filter catalog by country or region",
            options = DiscoverRegionOptions,
            selectedValue = selectedRegion,
            onSelect = { if (isPastModalDebounce()) selectedRegion = it },
            onDismiss = { if (isPastModalDebounce()) showRegionModal = false },
            restoreFocusRequester = regionTriggerRequester,
            modifier = modalKeyGuard,
        )

        VelvetTvPickerModal(
            visible = showMoodEraModal,
            title = "Mood & Era",
            subtitle = "Filter catalog by era or vibe",
            options = DiscoverMoodEraOptions,
            selectedValue = selectedMoodEra,
            onSelect = { if (isPastModalDebounce()) selectedMoodEra = it },
            onDismiss = { if (isPastModalDebounce()) showMoodEraModal = false },
            restoreFocusRequester = moodEraTriggerRequester,
            modifier = modalKeyGuard,
        )
    }
}

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
private fun DiscoverResetPill(
    label: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val reduceMotion = LocalVelvetReduceMotion.current
    val animMs = if (reduceMotion) 0 else VelvetFocusDurationMs
    val interaction = remember { MutableInteractionSource() }
    val focused by interaction.collectIsFocusedAsState()
    val pressed by interaction.collectIsPressedAsState()
    var selectDown by remember { mutableStateOf(false) }
    val isPressed = pressed || selectDown
    val shape = RoundedCornerShape(FocusCornerRadius)

    val bgColor by animateColorAsState(
        targetValue = if (focused) VelvetFg else Color(0x28000000),
        animationSpec = tween(animMs, easing = VelvetEaseOut),
        label = "discoverResetBg",
    )
    val borderColor by animateColorAsState(
        targetValue = if (focused) VelvetFg else Color(0x24FFFFFF),
        animationSpec = tween(animMs, easing = VelvetEaseOut),
        label = "discoverResetBorder",
    )
    val textColor by animateColorAsState(
        targetValue = if (focused) VelvetPureBlack else VelvetFg,
        animationSpec = tween(animMs, easing = VelvetEaseOut),
        label = "discoverResetText",
    )
    val scale by animateFloatAsState(
        targetValue = when {
            isPressed -> 0.97f
            focused -> VelvetFocusScale
            else -> 1f
        },
        animationSpec = tween(animMs, easing = VelvetEaseOut),
        label = "discoverResetScale",
    )

    Box(
        contentAlignment = Alignment.Center,
        modifier = modifier
            .height(34.dp)
            .onFocusChanged { if (!it.isFocused) selectDown = false }
            .graphicsLayer {
                scaleX = scale
                scaleY = scale
            }
            .clip(shape)
            .background(bgColor)
            .border(
                width = if (focused) VelvetFocusBorderWidth else 1.dp,
                color = borderColor,
                shape = shape,
            )
            .onPreviewKeyEvent { event ->
                val native = event.nativeKeyEvent
                if (!isDiscoverSelectKey(native.keyCode)) return@onPreviewKeyEvent false
                when (native.action) {
                    KeyEvent.ACTION_DOWN -> {
                        if (native.repeatCount == 0) selectDown = true
                        true
                    }
                    KeyEvent.ACTION_UP -> {
                        if (selectDown) {
                            selectDown = false
                            onClick()
                        }
                        true
                    }
                    else -> false
                }
            }
            .clickable(interactionSource = interaction, indication = null, onClick = onClick)
            .padding(horizontal = 12.dp),
    ) {
        Text(
            text = label,
            color = textColor,
            fontSize = 12.sp,
            fontWeight = FontWeight.Medium,
            maxLines = 1,
        )
    }
}
