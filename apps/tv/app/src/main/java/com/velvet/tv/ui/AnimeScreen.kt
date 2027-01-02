package com.velvet.tv.ui

import android.os.SystemClock
import android.view.KeyEvent
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.animation.expandHorizontally
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkHorizontally
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsFocusedAsState
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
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
import androidx.compose.ui.draw.clipToBounds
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
import com.velvet.tv.theme.FocusCornerRadius
import com.velvet.tv.theme.LocalVelvetReduceMotion
import com.velvet.tv.theme.TvSafeMarginX
import com.velvet.tv.theme.TvSafeMarginY
import com.velvet.tv.theme.VelvetEaseOut
import com.velvet.tv.theme.VelvetFg
import com.velvet.tv.theme.VelvetFocusBorderWidth
import com.velvet.tv.theme.VelvetFocusDurationMs
import com.velvet.tv.theme.VelvetFocusFill
import com.velvet.tv.theme.VelvetFocusRing
import com.velvet.tv.theme.VelvetFocusRingSoft
import com.velvet.tv.theme.VelvetMuted
import com.velvet.tv.theme.LocalVelvetSurfaceTheme
import com.velvet.tv.theme.VelvetSecondaryText
import com.velvet.tv.theme.surfaceCanvasColor
import com.velvet.tv.ui.components.RegisterPrimaryContentFocus
import com.velvet.tv.ui.components.VelvetGlidingFocusBox
import com.velvet.tv.ui.components.VelvetPickerOption
import com.velvet.tv.ui.components.VelvetPickerTriggerPill
import com.velvet.tv.ui.components.VelvetSkeletonHero
import com.velvet.tv.ui.components.VelvetSkeletonRow
import com.velvet.tv.ui.components.VelvetTvPickerModal
import com.velvet.tv.ui.components.velvetBlockFocusWhen
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch
import java.util.Calendar

private val AnimeKinds = listOf("Seasons" to "seasons", "Movies" to "movies")

private val AnimeSeasonOptions: List<VelvetPickerOption<String>> = listOf(
    VelvetPickerOption(value = "all", label = "All Seasons", subtitle = "Show anime from every season"),
    VelvetPickerOption(value = "winter", label = "Winter", subtitle = "January – March"),
    VelvetPickerOption(value = "spring", label = "Spring", subtitle = "April – June"),
    VelvetPickerOption(value = "summer", label = "Summer", subtitle = "July – September"),
    VelvetPickerOption(value = "fall", label = "Fall", subtitle = "October – December"),
)

internal fun currentAnimeYear(
    year: Int = Calendar.getInstance().get(Calendar.YEAR),
    month1Based: Int = Calendar.getInstance().get(Calendar.MONTH) + 1,
): Int = if (month1Based >= 10) year + 1 else year

internal fun buildAnimeYearOptions(
    maxYear: Int = currentAnimeYear(),
    minYear: Int = 2000,
): List<VelvetPickerOption<Int?>> = buildList {
    add(VelvetPickerOption(value = null, label = "All Years"))
    for (y in maxYear downTo minYear) {
        add(VelvetPickerOption(value = y, label = y.toString()))
    }
}

internal fun applyAnimeSeasonSelection(
    season: String,
    currentYear: Int?,
    latestYear: Int = currentAnimeYear(),
): Pair<String, Int?> =
    if (season != "all" && currentYear == null) season to latestYear else season to currentYear

internal fun applyAnimeYearSelection(
    year: Int?,
    currentSeason: String,
): Pair<String, Int?> =
    if (year == null) "all" to null else currentSeason to year

private const val MODAL_INPUT_DEBOUNCE_MS = 380L

private fun shortSeasonLabel(value: String): String = when (value) {
    "winter" -> "Winter"
    "spring" -> "Spring"
    "summer" -> "Summer"
    "fall" -> "Fall"
    else -> "All"
}

private fun isSelectKey(keyCode: Int): Boolean =
    keyCode == KeyEvent.KEYCODE_DPAD_CENTER ||
        keyCode == KeyEvent.KEYCODE_ENTER ||
        keyCode == KeyEvent.KEYCODE_NUMPAD_ENTER

@OptIn(ExperimentalTvMaterial3Api::class, ExperimentalFoundationApi::class)
@Composable
fun AnimeScreen(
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
    val reduceMotion = LocalVelvetReduceMotion.current
    val latestAnimeYear = remember { currentAnimeYear() }
    val animeYearOptions = remember(latestAnimeYear) { buildAnimeYearOptions(maxYear = latestAnimeYear) }
    var selectedKindIdx by remember { mutableIntStateOf(0) }
    var selectedSeason by remember { mutableStateOf("all") }
    var selectedYear by remember { mutableStateOf<Int?>(null) }
    var showSeasonModal by remember { mutableStateOf(false) }
    var showYearModal by remember { mutableStateOf(false) }
    var modalOpenedAtMs by remember { mutableLongStateOf(0L) }
    var sawModalOkDown by remember { mutableStateOf(false) }
    var heroResetTick by remember { mutableIntStateOf(0) }

    val activeKind = AnimeKinds[selectedKindIdx].second
    val isMovies = activeKind == "movies" || activeKind == "movie"
    val effectiveSeason = if (isMovies) "all" else selectedSeason
    val cacheKey = "${activeKind}_${effectiveSeason}_${selectedYear ?: "all"}"

    var feed by remember(cacheKey) { mutableStateOf(TvBrowseFeedCache.animeByKey[cacheKey]) }
    var isLoading by remember(cacheKey) { mutableStateOf(feed == null) }
    var errorMessage by remember(cacheKey) { mutableStateOf<String?>(null) }
    var didInitialFocus by remember { mutableStateOf(false) }

    val heroPlayRequester = remember { FocusRequester() }
    val seasonsTabRequester = remember { FocusRequester() }
    val moviesTabRequester = remember { FocusRequester() }
    val seasonTriggerRequester = remember { FocusRequester() }
    val yearTriggerRequester = remember { FocusRequester() }
    val listState = rememberLazyListState()
    val scope = rememberCoroutineScope()
    val rowsState = remember(cacheKey) { mutableStateListOf<PaginatedRowState>() }
    val heroHasFocusState = remember { mutableStateOf(true) }
    val filterBarHasFocusState = remember { mutableStateOf(false) }
    var heroHasFocus by heroHasFocusState
    var filterBarHasFocus by filterBarHasFocusState
    var heroPlayFocused by remember { mutableStateOf(false) }
    val topSectionHasFocus = heroHasFocus || filterBarHasFocus
    val anyModalOpen = showSeasonModal || showYearModal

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

    val openSeasonModal = {
        modalOpenedAtMs = SystemClock.uptimeMillis()
        sawModalOkDown = false
        showSeasonModal = true
    }
    val openYearModal = {
        modalOpenedAtMs = SystemClock.uptimeMillis()
        sawModalOkDown = false
        showYearModal = true
    }
    val isPastModalDebounce: () -> Boolean = {
        SystemClock.uptimeMillis() - modalOpenedAtMs >= MODAL_INPUT_DEBOUNCE_MS
    }

    LaunchedEffect(cacheKey) {
        val cached = TvBrowseFeedCache.animeByKey[cacheKey]
        if (cached != null) {
            feed = cached
            isLoading = false
        } else if (feed == null) {
            isLoading = true
        }
        errorMessage = null
        try {
            val loaded = bridge.getAnimeRowsFeed(
                kind = activeKind,
                season = effectiveSeason,
                year = selectedYear,
            )
            TvBrowseFeedCache.animeByKey[cacheKey] = loaded
            feed = loaded
        } catch (ce: CancellationException) {
            throw ce
        } catch (err: Exception) {
            if (feed == null) {
                errorMessage = err.message ?: "Failed to load Anime catalog"
            }
        }
        isLoading = false
    }

    val heroPool = remember(feed, cacheKey) {
        val f = feed ?: return@remember emptyList()
        val raw = f.heroPool.ifEmpty {
            listOfNotNull(f.hero) + f.rows.take(3).flatMap { it.items.take(4) }
        }
        buildHeroPool(raw, "anime_$cacheKey")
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

    RegisterPrimaryContentFocus(if (activeHero != null) heroPlayRequester else seasonsTabRequester)

    HeroDwellPreloadEffect(bridge = bridge, hero = activeHero, playFocused = heroPlayFocused && !anyModalOpen)

    LaunchedEffect(feed, cacheKey, showTop10Row) {
        val f = feed ?: return@LaunchedEffect
        rowsState.clear()
        rowsState.addAll(
            buildInitialPaginatedRows(
                rows = f.rows,
                saltPrefix = "anime_$cacheKey",
                activeHero = heroPool.firstOrNull() ?: f.hero,
                showTop10Row = showTop10Row,
            ),
        )
    }

    LaunchedEffect(feed != null) {
        if (feed != null && !didInitialFocus) {
            didInitialFocus = true
            withFrameNanos { }
            runCatching {
                if (activeHero != null) heroPlayRequester.requestFocus()
                else seasonsTabRequester.requestFocus()
            }
        }
    }

    val floatingFilterBar: @Composable (Modifier) -> Unit = { barModifier ->
        val animMs = if (reduceMotion) 0 else VelvetFocusDurationMs
        val expandMs = if (reduceMotion) 0 else 160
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
            VelvetGlidingFocusBox(
                modifier = Modifier
                    .clip(RoundedCornerShape(FocusCornerRadius + 2.dp))
                    .background(Color(0x36000000))
                    .border(1.dp, Color(0x22FFFFFF), RoundedCornerShape(FocusCornerRadius + 2.dp))
                    .clipToBounds()
                    .padding(3.dp),
                cornerRadius = FocusCornerRadius,
                fillColor = VelvetFocusFill,
                borderColor = VelvetFocusRing,
                borderWidth = VelvetFocusBorderWidth,
            ) {
                Row(
                    horizontalArrangement = Arrangement.spacedBy(4.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    AnimeKinds.forEachIndexed { idx, _ ->
                        val isSelected = idx == selectedKindIdx
                        val interaction = remember { MutableInteractionSource() }
                        val focused by interaction.collectIsFocusedAsState()
                        val pressed by interaction.collectIsPressedAsState()
                        var selectDown by remember { mutableStateOf(false) }
                        val isPressed = pressed || selectDown
                        val shape = RoundedCornerShape(FocusCornerRadius)
                        val selectKind = { selectedKindIdx = idx }
                        val bgColor by animateColorAsState(
                            targetValue = if (!focused && isSelected) Color(0x2EFFFFFF) else Color.Transparent,
                            animationSpec = tween(animMs, easing = VelvetEaseOut),
                            label = "animeKindBg",
                        )
                        val borderColor by animateColorAsState(
                            targetValue = if (!focused && isSelected) VelvetFocusRingSoft else Color.Transparent,
                            animationSpec = tween(animMs, easing = VelvetEaseOut),
                            label = "animeKindBorder",
                        )
                        val textColor by animateColorAsState(
                            targetValue = when {
                                focused || isSelected -> VelvetFg
                                else -> VelvetSecondaryText
                            },
                            animationSpec = tween(animMs, easing = VelvetEaseOut),
                            label = "animeKindText",
                        )
                        val scale by animateFloatAsState(
                            targetValue = if (isPressed) 0.97f else 1f,
                            animationSpec = tween(animMs, easing = VelvetEaseOut),
                            label = "animeKindScale",
                        )
                        Box(
                            contentAlignment = Alignment.Center,
                            modifier = Modifier
                                .height(30.dp)
                                .then(
                                    if (idx == 0) Modifier.focusRequester(seasonsTabRequester)
                                    else Modifier.focusRequester(moviesTabRequester),
                                )
                                .onFocusChanged { state ->
                                    if (!state.isFocused) {
                                        selectDown = false
                                    } else {
                                        filterBarHasFocusState.value = true
                                        snapListToTop(scope, listState) {
                                            heroHasFocusState.value || filterBarHasFocusState.value
                                        }
                                    }
                                }
                                .clampDpadUp()
                                .focusProperties {
                                    if (activeHero != null) down = heroPlayRequester
                                    if (idx == 1) {
                                        left = seasonsTabRequester
                                        right = if (isMovies) yearTriggerRequester else seasonTriggerRequester
                                    } else {
                                        right = moviesTabRequester
                                    }
                                }
                                .glidingFocusTarget(key = idx)
                                .graphicsLayer {
                                    scaleX = scale
                                    scaleY = scale
                                }
                                .clip(shape)
                                .background(bgColor)
                                .border(1.dp, borderColor, shape)
                                .onPreviewKeyEvent { event ->
                                    val native = event.nativeKeyEvent
                                    if (idx == 0 &&
                                        native.action == KeyEvent.ACTION_DOWN &&
                                        native.keyCode == KeyEvent.KEYCODE_DPAD_LEFT
                                    ) {
                                        onExpandNav()
                                        return@onPreviewKeyEvent true
                                    }
                                    if (!isSelectKey(native.keyCode)) return@onPreviewKeyEvent false
                                    when (native.action) {
                                        KeyEvent.ACTION_DOWN -> {
                                            if (native.repeatCount == 0) selectDown = true
                                            true
                                        }
                                        KeyEvent.ACTION_UP -> {
                                            if (selectDown) {
                                                selectDown = false
                                                selectKind()
                                            }
                                            true
                                        }
                                        else -> false
                                    }
                                }
                                .clickable(
                                    interactionSource = interaction,
                                    indication = null,
                                    onClick = selectKind,
                                )
                                .padding(horizontal = 13.dp),
                        ) {
                            Text(
                                text = if (idx == 0) strings.animeSeries else strings.animeMovies,
                                color = textColor,
                                fontSize = 12.5.sp,
                                fontWeight = if (isSelected || focused) FontWeight.SemiBold else FontWeight.Medium,
                                maxLines = 1,
                            )
                        }
                    }
                }
            }

            Spacer(Modifier.width(4.dp))

            AnimatedVisibility(
                visible = !isMovies,
                enter = fadeIn(tween(animMs, easing = VelvetEaseOut)) +
                    expandHorizontally(tween(expandMs, easing = VelvetEaseOut)),
                exit = fadeOut(tween(animMs, easing = VelvetEaseOut)) +
                    shrinkHorizontally(tween(expandMs, easing = VelvetEaseOut)),
                modifier = Modifier.velvetBlockFocusWhen(isMovies),
            ) {
                VelvetPickerTriggerPill(
                    prefix = "${strings.animeSeason}:",
                    value = if (selectedSeason == "all") strings.filterAll else shortSeasonLabel(selectedSeason),
                    isExpanded = showSeasonModal,
                    active = selectedSeason != "all",
                    modifier = Modifier
                        .focusRequester(seasonTriggerRequester)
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
                            left = moviesTabRequester
                            right = yearTriggerRequester
                        },
                    onClick = openSeasonModal,
                )
            }

            VelvetPickerTriggerPill(
                prefix = "${strings.animeYear}:",
                value = selectedYear?.toString() ?: strings.filterAll,
                isExpanded = showYearModal,
                active = selectedYear != null,
                modifier = Modifier
                    .focusRequester(yearTriggerRequester)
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
                        left = if (isMovies) moviesTabRequester else seasonTriggerRequester
                    },
                onClick = openYearModal,
            )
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
            if (activeHero != null) {
                FullHeroBackdropLayer(
                    item = activeHero,
                    listState = listState,
                )
            }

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
                errorMessage != null && feed == null -> {
                    Box(
                        modifier = Modifier
                            .fillMaxSize()
                            .padding(start = VelvetFullBleedStart, end = TvSafeMarginX),
                        contentAlignment = Alignment.Center,
                    ) {
                        Text(errorMessage.orEmpty(), color = VelvetMuted, fontSize = 14.sp)
                    }
                }
                else -> {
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
                                item(key = "anime_hero") {
                                    Box(modifier = Modifier.fillMaxWidth()) {
                                        CinemaHero(
                                            item = activeHero,
                                            eyebrow = if (isMovies) "ANIME FILM" else "ANIME",
                                            playFocusRequester = heroPlayRequester,
                                            onPlay = { onPlayNow(activeHero.mediaType, activeHero.id) },
                                            onMoreInfo = { onOpenDetail(activeHero.mediaType, activeHero.id) },
                                            onExpandNav = onExpandNav,
                                            heroHeightDp = 368,
                                            topContentPaddingDp = 56,
                                            upFocusRequester = seasonsTabRequester,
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
                                item(key = "anime_filter_bar") {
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
            val isDismissOrSelect = isSelectKey(code) ||
                code == KeyEvent.KEYCODE_BACK ||
                code == KeyEvent.KEYCODE_DEL ||
                code == KeyEvent.KEYCODE_ESCAPE
            if (!isDismissOrSelect) return@onPreviewKeyEvent false

            if (!isPastModalDebounce()) {
                return@onPreviewKeyEvent true
            }
            if (isSelectKey(code)) {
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
            visible = showSeasonModal,
            title = "Anime Season",
            subtitle = "Filter catalog by broadcast season",
            options = AnimeSeasonOptions,
            selectedValue = selectedSeason,
            onSelect = { chosen ->
                if (isPastModalDebounce()) {
                    val (nextSeason, nextYear) = applyAnimeSeasonSelection(chosen, selectedYear, latestAnimeYear)
                    selectedSeason = nextSeason
                    selectedYear = nextYear
                }
            },
            onDismiss = { if (isPastModalDebounce()) showSeasonModal = false },
            restoreFocusRequester = seasonTriggerRequester,
            modifier = modalKeyGuard,
        )

        VelvetTvPickerModal(
            visible = showYearModal,
            title = "Release Year",
            subtitle = "Filter catalog by release year",
            options = animeYearOptions,
            selectedValue = selectedYear,
            onSelect = { chosen ->
                if (isPastModalDebounce()) {
                    val (nextSeason, nextYear) = applyAnimeYearSelection(chosen, selectedSeason)
                    selectedSeason = nextSeason
                    selectedYear = nextYear
                }
            },
            onDismiss = { if (isPastModalDebounce()) showYearModal = false },
            restoreFocusRequester = yearTriggerRequester,
            modifier = modalKeyGuard,
        )
    }
}
