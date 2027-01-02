package com.velvet.tv.ui

import android.view.KeyEvent
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.Crossfade
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.focusGroup
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsFocusedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.gestures.BringIntoViewSpec
import androidx.compose.foundation.gestures.LocalBringIntoViewSpec
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.platform.LocalDensity
import androidx.tv.foundation.lazy.list.TvLazyRow
import androidx.tv.foundation.lazy.list.itemsIndexed
import androidx.tv.foundation.lazy.list.rememberTvLazyListState
import androidx.tv.material3.ExperimentalTvMaterial3Api
import androidx.tv.material3.Text
import coil.compose.AsyncImage
import com.velvet.tv.TvRoutes
import com.velvet.tv.data.CategoryFeed
import com.velvet.tv.data.TvAvatarCatalog
import com.velvet.tv.data.VelvetCoreBridge
import com.velvet.tv.model.EpisodeItem
import com.velvet.tv.model.HomeFeed
import com.velvet.tv.model.MediaDetail
import com.velvet.tv.model.MediaItem
import com.velvet.tv.model.TvNavTab
import com.velvet.tv.model.TvProfile
import com.velvet.tv.theme.FocusCornerRadius
import com.velvet.tv.theme.TvSafeMarginX
import com.velvet.tv.theme.TvSafeMarginY
import com.velvet.tv.theme.VelvetEaseOut
import com.velvet.tv.theme.VelvetFg
import com.velvet.tv.theme.VelvetFocusRing
import com.velvet.tv.theme.VelvetMuted
import com.velvet.tv.theme.VelvetPureBlack
import com.velvet.tv.theme.VelvetRed
import com.velvet.tv.theme.VelvetSecondaryText
import com.velvet.tv.theme.VelvetStar
import com.velvet.tv.theme.LocalVelvetReduceMotion
import com.velvet.tv.theme.LocalVelvetSurfaceTheme
import com.velvet.tv.theme.VelvetSurface
import com.velvet.tv.theme.VelvetWarmWhite
import com.velvet.tv.theme.surfaceCanvasColor
import com.velvet.tv.ui.components.LocalVelvetLogoLoader
import com.velvet.tv.ui.components.RegisterPrimaryContentFocus
import com.velvet.tv.ui.components.VelvetIcons
import com.velvet.tv.ui.components.VelvetMediaCard
import com.velvet.tv.ui.components.VelvetPrimaryPill
import com.velvet.tv.ui.components.VelvetSecondaryPill
import com.velvet.tv.ui.components.VelvetSkeletonBox
import com.velvet.tv.ui.components.VelvetSkeletonHero
import com.velvet.tv.ui.components.VelvetSkeletonRow
import com.velvet.tv.ui.components.truncateAtWordBoundary
import com.velvet.tv.ui.components.velvetBlockFocusWhen
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import java.util.Locale
import kotlin.random.Random

internal val VelvetContentStart = TvSafeMarginX // 24.dp overscan-safe X margin at 960x540dp
internal val VelvetFullBleedStart = TvRoutes.LEFT_RAIL_WIDTH_DP.dp + TvSafeMarginX // 92.dp

internal object TvSessionRandom {
    val seed: Long = System.nanoTime()
}

internal fun shuffleOncePerSession(items: List<MediaItem>, rowSalt: String): List<MediaItem> {
    if (items.size <= 1) return items
    val rng = Random(TvSessionRandom.seed xor rowSalt.hashCode().toLong())
    return items.shuffled(rng)
}

internal fun buildHeroPool(candidates: List<MediaItem>, salt: String, maxItems: Int = 8): List<MediaItem> {
    val deduped = candidates.distinctBy { "${it.mediaType}:${it.id}" }
    val withBackdrop = deduped.filter { !it.backdropUrl.isNullOrBlank() }
    val base = if (withBackdrop.isNotEmpty()) withBackdrop else deduped
    return shuffleOncePerSession(base, "hero_$salt").take(maxItems)
}

@OptIn(ExperimentalComposeUiApi::class)
internal fun Modifier.clampDpadUp(): Modifier =
    this
        .focusProperties { up = FocusRequester.Cancel }
        .onPreviewKeyEvent { event ->
            val native = event.nativeKeyEvent
            native.action == KeyEvent.ACTION_DOWN && native.keyCode == KeyEvent.KEYCODE_DPAD_UP
        }

internal data class PaginatedRowState(
    val title: String,
    val sourceKey: String?,
    val items: List<MediaItem>,
    val isContinueWatching: Boolean = false,
    val page: Int = 1,
    val isLoading: Boolean = false,
    val exhausted: Boolean = false,
)

/**
 * Tracks multi-show randomized hero rotation without stealing focus or disrupting rows.
 * Rotates every ~11s only while [isVisible] is true.
 */
@Composable
internal fun rememberHeroCarouselItem(
    pool: List<MediaItem>,
    isVisible: Boolean,
    intervalMs: Long = 8_500L,
    interactionResetTick: Int = 0,
): Triple<MediaItem?, Int, Int> {
    val poolKey = remember(pool) { pool.joinToString("|") { "${it.mediaType}:${it.id}" } }
    var currentIndex by remember(poolKey) { mutableIntStateOf(0) }
    val safeIndex = if (pool.isNotEmpty()) currentIndex % pool.size else 0

    LaunchedEffect(poolKey, isVisible, pool.size, intervalMs, interactionResetTick) {
        if (pool.size <= 1 || !isVisible) return@LaunchedEffect
        while (true) {
            delay(intervalMs)
            currentIndex = (currentIndex + 1) % pool.size
        }
    }

    val active = pool.getOrNull(safeIndex)
    return Triple(active, safeIndex, pool.size)
}

/**
 * In-memory feed cache shared across browse tabs so switching tabs renders cached content
 * immediately without flashing full-screen loading walls.
 */
internal object TvBrowseFeedCache {
    private const val MAX_DETAIL_CACHE = 32
    private const val MAX_EPISODES_CACHE = 48

    @Volatile var homeFeed: HomeFeed? = null
    val homeTabFeeds: MutableMap<TvNavTab, CategoryFeed> = mutableMapOf()
    @Volatile var moviesFeed: CategoryFeed? = null
    val discoverByKey: MutableMap<String, CategoryFeed> = mutableMapOf()
    val animeByKey: MutableMap<String, CategoryFeed> = mutableMapOf()

    private val detailByKey = object : LinkedHashMap<String, MediaDetail>(MAX_DETAIL_CACHE, 0.75f, true) {
        override fun removeEldestEntry(eldest: MutableMap.MutableEntry<String, MediaDetail>?): Boolean =
            size > MAX_DETAIL_CACHE
    }
    private val episodesByKey = object : LinkedHashMap<String, List<EpisodeItem>>(MAX_EPISODES_CACHE, 0.75f, true) {
        override fun removeEldestEntry(eldest: MutableMap.MutableEntry<String, List<EpisodeItem>>?): Boolean =
            size > MAX_EPISODES_CACHE
    }

    fun getDetail(key: String): MediaDetail? = synchronized(detailByKey) { detailByKey[key] }

    fun putDetail(key: String, detail: MediaDetail) {
        synchronized(detailByKey) { detailByKey[key] = detail }
    }

    fun getEpisodes(key: String): List<EpisodeItem>? = synchronized(episodesByKey) { episodesByKey[key] }

    fun putEpisodes(key: String, episodes: List<EpisodeItem>) {
        synchronized(episodesByKey) { episodesByKey[key] = episodes }
    }

    fun clear() {
        homeFeed = null
        homeTabFeeds.clear()
        moviesFeed = null
        discoverByKey.clear()
        animeByKey.clear()
        synchronized(detailByKey) { detailByKey.clear() }
        synchronized(episodesByKey) { episodesByKey.clear() }
    }
}

internal fun applyPaginatedLoadMore(
    rows: MutableList<PaginatedRowState>,
    rowIndex: Int,
    bridge: VelvetCoreBridge,
    scope: kotlinx.coroutines.CoroutineScope,
) {
    val current = rows.getOrNull(rowIndex) ?: return
    val sourceKey = current.sourceKey?.takeIf { it.isNotBlank() } ?: return
    if (current.isLoading || current.exhausted || current.isContinueWatching) return

    rows[rowIndex] = current.copy(isLoading = true)
    val nextPage = current.page + 1
    scope.launch {
        val fetched = try {
            bridge.getCategoryFeedPage(sourceKey, nextPage)
        } catch (ce: CancellationException) {
            rows.getOrNull(rowIndex)?.let { rows[rowIndex] = it.copy(isLoading = false) }
            throw ce
        } catch (_: Exception) {
            emptyList()
        }
        val latest = rows.getOrNull(rowIndex) ?: return@launch
        if (latest.sourceKey != sourceKey) return@launch
        val seen = latest.items.map { "${it.mediaType}:${it.id}" }.toHashSet()
        val unique = fetched.filter { seen.add("${it.mediaType}:${it.id}") }
        rows[rowIndex] = if (fetched.isEmpty() || unique.isEmpty()) {
            latest.copy(isLoading = false, exhausted = true)
        } else {
            latest.copy(
                items = latest.items + unique,
                page = nextPage,
                isLoading = false,
                exhausted = nextPage >= 25,
            )
        }
    }
}

internal fun antiDuplicateAcrossRows(
    items: List<MediaItem>,
    prevRowCols: Map<String, Int>,
    priorFirstCols: Set<String>,
): List<MediaItem> {
    val distinct = items.distinctBy { "${it.mediaType}:${it.id}" }
    if (distinct.size <= 1 || prevRowCols.isEmpty()) return distinct
    val remaining = distinct.toMutableList()
    val placed = ArrayList<MediaItem>(distinct.size)
    while (remaining.isNotEmpty()) {
        val col = placed.size
        // Prefer items not adjacent (|colA - colB| <= 1) to previous row and not repeated in early visible slots.
        var pickIdx = remaining.indexOfFirst { cand ->
            val key = "${cand.mediaType}:${cand.id}"
            val prevCol = prevRowCols[key]
            val farFromPrev = prevCol == null || kotlin.math.abs(col - prevCol) > 1
            farFromPrev && (col >= 4 || key !in priorFirstCols)
        }
        if (pickIdx < 0) {
            pickIdx = remaining.indexOfFirst { cand ->
                val prevCol = prevRowCols["${cand.mediaType}:${cand.id}"]
                prevCol == null || kotlin.math.abs(col - prevCol) > 1
            }
        }
        if (pickIdx < 0) pickIdx = 0
        placed.add(remaining.removeAt(pickIdx))
    }
    return placed
}

internal fun buildInitialPaginatedRows(
    rows: List<com.velvet.tv.data.MediaRow>,
    saltPrefix: String,
    activeHero: MediaItem? = null,
    continueWatching: List<MediaItem> = emptyList(),
    shuffleRows: Boolean = true,
    showTop10Row: Boolean = true,
    continueWatchingTitle: String = "Continue Watching",
): List<PaginatedRowState> {
    val built = mutableListOf<PaginatedRowState>()
    if (continueWatching.isNotEmpty()) {
        built.add(
            PaginatedRowState(
                title = continueWatchingTitle,
                sourceKey = null,
                items = continueWatching,
                isContinueWatching = true,
                exhausted = true,
            ),
        )
    }
    var dedupedFirstContent = false
    var prevRowCols: Map<String, Int> = emptyMap()
    val priorFirstCols = HashSet<String>()
    rows.forEachIndexed { idx, row ->
        if (!showTop10Row && (row.title.contains("Top 10", ignoreCase = true) || row.sourceKey?.contains("top_10", ignoreCase = true) == true)) {
            return@forEachIndexed
        }
        val rawItems = if (shuffleRows) {
            shuffleOncePerSession(row.items, "${saltPrefix}_${idx}_${row.sourceKey ?: row.title}")
        } else {
            row.items
        }
        val heroFiltered = if (!dedupedFirstContent) {
            dedupedFirstContent = true
            deduplicateHeroItem(rawItems, activeHero)
        } else {
            rawItems
        }
        val cleaned = antiDuplicateAcrossRows(heroFiltered, prevRowCols, priorFirstCols)
        if (cleaned.isNotEmpty()) {
            prevRowCols = cleaned.mapIndexed { col, item -> "${item.mediaType}:${item.id}" to col }.toMap()
            cleaned.take(4).forEach { priorFirstCols.add("${it.mediaType}:${it.id}") }
            built.add(
                PaginatedRowState(
                    title = row.title,
                    sourceKey = row.sourceKey,
                    items = cleaned,
                    exhausted = row.sourceKey.isNullOrBlank(),
                ),
            )
        }
    }
    return built
}

private val TmdbGenreNames: Map<Long, String> = mapOf(
    28L to "Action",
    12L to "Adventure",
    16L to "Animation",
    35L to "Comedy",
    80L to "Crime",
    99L to "Documentary",
    18L to "Drama",
    10751L to "Family",
    14L to "Fantasy",
    36L to "History",
    27L to "Horror",
    10402L to "Music",
    9648L to "Mystery",
    10749L to "Romance",
    878L to "Sci-Fi",
    53L to "Thriller",
    10752L to "War",
    37L to "Western",
    10759L to "Action & Adventure",
    10762L to "Kids",
    10765L to "Sci-Fi & Fantasy",
    10768L to "War & Politics",
)

private val RailTabs: List<Triple<TvNavTab, String, ImageVector>> = listOf(
    Triple(TvNavTab.Search, "Search", VelvetIcons.Search),
    Triple(TvNavTab.Home, "Home", VelvetIcons.Home),
    Triple(TvNavTab.Discover, "Discover", VelvetIcons.Discover),
    Triple(TvNavTab.NewPopular, "New & Popular", VelvetIcons.NewPopular),
    Triple(TvNavTab.TvShows, "TV Shows", VelvetIcons.TvShows),
    Triple(TvNavTab.Movies, "Movies", VelvetIcons.Movies),
    Triple(TvNavTab.Anime, "Anime", VelvetIcons.Anime),
    Triple(TvNavTab.MyList, "My List", VelvetIcons.MyList),
    Triple(TvNavTab.Settings, "Settings", VelvetIcons.Settings),
)

// Shared exact top-left anchor coordinates for ProfileAvatarThumb in BOTH collapsed & expanded rail.
// Collapsed rail width = 68.dp; (68 - 34) / 2 = 17.dp -> avatar pinned at exact (x=17dp, y=20dp).
private val RailAvatarSize = 34.dp
private val RailAvatarStartX = 17.dp
private val RailAvatarTopY = TvSafeMarginY + 6.dp // 20.dp
private val SidebarProfileRowTopY = RailAvatarTopY - 6.dp // 14.dp
private val SidebarProfileRowStartX = RailAvatarStartX - 8.dp // 9.dp

private val RailItemHeight = 36.dp
private val RailItemSpacing = 4.dp
private val SidebarItemHeight = 38.dp
private val SidebarItemSpacing = 3.dp

internal val TvRowCardWidth = 204.dp
internal val TvRowCardHeight = 115.dp

/**
 * Guarantees D-pad Center / Enter immediately activates the focused control without getting
 * dropped when a sidebar or overlay dismisses mid-keypress.
 */
internal fun Modifier.tvActivateOnOk(onActivate: () -> Unit): Modifier =
    this.onPreviewKeyEvent { event ->
        val native = event.nativeKeyEvent
        val isSelect = native.keyCode == KeyEvent.KEYCODE_DPAD_CENTER ||
            native.keyCode == KeyEvent.KEYCODE_ENTER ||
            native.keyCode == KeyEvent.KEYCODE_NUMPAD_ENTER
        if (!isSelect) return@onPreviewKeyEvent false
        when (native.action) {
            KeyEvent.ACTION_DOWN -> {
                if (native.repeatCount == 0) {
                    onActivate()
                }
                true
            }
            KeyEvent.ACTION_UP -> true
            else -> false
        }
    }

internal fun deduplicateHeroItem(items: List<MediaItem>, hero: MediaItem?): List<MediaItem> {
    if (hero == null) return items
    val filtered = items.filterNot { it.id == hero.id && it.mediaType == hero.mediaType }
    return if (filtered.isNotEmpty()) filtered else items
}

@Composable
private fun ProfileAvatarThumb(
    activeProfile: TvProfile?,
    sizeDp: Int,
    cornerDp: Int = 9,
    modifier: Modifier = Modifier,
) {
    val bg = Color(activeProfile?.avatarBgHex ?: 0xFF1F1F24L)
    val avatarKey = activeProfile?.avatarRes?.ifBlank { "f-red" } ?: "f-red"
    val resId = remember(avatarKey) { TvAvatarCatalog.drawableResFor(avatarKey) }
    Box(
        modifier = modifier
            .size(sizeDp.dp)
            .clip(RoundedCornerShape(cornerDp.dp))
            .background(bg),
        contentAlignment = Alignment.Center,
    ) {
        Image(
            painter = painterResource(resId),
            contentDescription = activeProfile?.name ?: "Profile",
            contentScale = ContentScale.Crop,
            modifier = Modifier.fillMaxSize(),
        )
    }
}

private fun localizedTabLabel(tab: TvNavTab, s: TvStrings): String = when (tab) {
    TvNavTab.Search -> s.navSearch
    TvNavTab.Home -> s.navHome
    TvNavTab.Discover -> s.navDiscover
    TvNavTab.NewPopular -> s.navNewPopular
    TvNavTab.TvShows -> s.navTvShows
    TvNavTab.Movies -> s.navMovies
    TvNavTab.Anime -> s.navAnime
    TvNavTab.MyList -> s.navMyList
    TvNavTab.Settings -> s.navSettings
}

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
fun TvLeftRail(
    activeTab: TvNavTab,
    activeProfile: TvProfile? = null,
    onSelectTab: (TvNavTab) -> Unit,
    onExpandNav: () -> Unit,
    modifier: Modifier = Modifier,
    showAnimeTab: Boolean = true,
    onEnterContent: () -> Unit = {},
    isFullBleed: Boolean = false,
    isSidebarExpanded: Boolean = false,
) {
    val strings = LocalTvStrings.current
    val reduceMotion = LocalVelvetReduceMotion.current
    val canvasColor = surfaceCanvasColor(LocalVelvetSurfaceTheme.current)
    val visibleTabs = remember(showAnimeTab) {
        if (showAnimeTab) RailTabs else RailTabs.filter { it.first != TvNavTab.Anime }
    }
    val railAlpha by animateFloatAsState(
        targetValue = if (isSidebarExpanded) 0f else 1f,
        animationSpec = tween(durationMillis = if (reduceMotion) 0 else 140, easing = VelvetEaseOut),
        label = "collapsedRailAlpha",
    )

    // Purely visual collapsed rail (non-focusable): D-pad Left/Up/Down never traps into collapsed icons.
    // Pressing Back (or explicit expand trigger) opens the full Netflix-style ExpandedNavSidebar directly.
    Box(
        modifier = modifier
            .width(if (isFullBleed) 132.dp else TvRoutes.LEFT_RAIL_WIDTH_DP.dp)
            .fillMaxHeight()
            .graphicsLayer { alpha = railAlpha }
            .focusProperties { canFocus = false }
            .background(
                if (isFullBleed) {
                    Brush.horizontalGradient(
                        colorStops = arrayOf(
                            0.0f to canvasColor.copy(alpha = 0.72f),
                            0.38f to canvasColor.copy(alpha = 0.44f),
                            0.72f to canvasColor.copy(alpha = 0.14f),
                            1.0f to Color.Transparent,
                        ),
                    )
                } else {
                    Brush.horizontalGradient(
                        colorStops = arrayOf(
                            0.0f to VelvetPureBlack.copy(alpha = 0.88f),
                            0.68f to VelvetPureBlack.copy(alpha = 0.42f),
                            1.0f to Color.Transparent,
                        ),
                    )
                },
            ),
    ) {
        Box(
            modifier = Modifier
                .width(TvRoutes.LEFT_RAIL_WIDTH_DP.dp)
                .fillMaxHeight(),
        ) {
            Box(
                modifier = Modifier
                    .align(Alignment.TopStart)
                    .padding(start = RailAvatarStartX, top = RailAvatarTopY)
                    .size(RailAvatarSize)
                    .clip(RoundedCornerShape(FocusCornerRadius)),
            ) {
                ProfileAvatarThumb(
                    activeProfile = activeProfile,
                    sizeDp = 34,
                    cornerDp = 9,
                )
            }

            Column(
                modifier = Modifier
                    .fillMaxSize()
                    .padding(top = RailAvatarTopY + RailAvatarSize + 18.dp, bottom = TvSafeMarginY),
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.spacedBy(RailItemSpacing),
            ) {
                visibleTabs.forEach { (tab, label, icon) ->
                    val isActive = tab == activeTab
                    Column(
                        horizontalAlignment = Alignment.CenterHorizontally,
                        verticalArrangement = Arrangement.Center,
                        modifier = Modifier.size(width = 44.dp, height = RailItemHeight),
                    ) {
                        Image(
                            imageVector = icon,
                            contentDescription = localizedTabLabel(tab, strings),
                            modifier = Modifier.size(19.dp),
                            colorFilter = ColorFilter.tint(
                                if (isActive) VelvetFg else VelvetFg.copy(alpha = 0.44f),
                            ),
                        )
                    }
                }
            }
        }
    }
}

@OptIn(ExperimentalTvMaterial3Api::class, ExperimentalComposeUiApi::class)
@Composable
fun ExpandedNavSidebar(
    visible: Boolean,
    activeTab: TvNavTab,
    activeProfile: TvProfile? = null,
    onSelectTab: (TvNavTab) -> Unit,
    onOpenProfiles: () -> Unit,
    onDismiss: () -> Unit,
    modifier: Modifier = Modifier,
    showAnimeTab: Boolean = true,
    initialFocusRequester: FocusRequester? = null,
) {
    val strings = LocalTvStrings.current
    val reduceMotion = LocalVelvetReduceMotion.current
    val mainTabs = remember(showAnimeTab) {
        RailTabs.filter { it.first != TvNavTab.Settings && (showAnimeTab || it.first != TvNavTab.Anime) }
    }
    val activeMainIdx = remember(mainTabs, activeTab) {
        mainTabs.indexOfFirst { it.first == activeTab }
    }
    val profileRequester = remember { FocusRequester() }
    val tabRequesters = remember(mainTabs.size) { List(mainTabs.size) { FocusRequester() } }
    val settingsRequester = remember { FocusRequester() }
    val internalRequester = remember { FocusRequester() }
    val activeItemRequester = initialFocusRequester ?: internalRequester
    var pendingDismissKeyCode by remember(visible) { mutableStateOf<Int?>(null) }

    // Netflix-style full-height horizontal black gradient (zero rectangular panel/card, zero item boxes).
    // ProfileAvatarThumb stays locked at exact (17.dp, 20.dp) so opening/closing never teleports.
    AnimatedVisibility(
        visible = visible,
        enter = fadeIn(tween(if (reduceMotion) 0 else 170, easing = VelvetEaseOut)),
        exit = fadeOut(tween(if (reduceMotion) 0 else 120, easing = VelvetEaseOut)),
        modifier = modifier.fillMaxSize(),
    ) {
        Box(
            modifier = Modifier
                .fillMaxSize()
                .velvetBlockFocusWhen(!visible)
                .background(
                    Brush.horizontalGradient(
                        colorStops = arrayOf(
                            0.0f to Color(0xF5000000),  // ~0.96f
                            0.20f to Color(0xD9000000), // ~0.85f
                            0.44f to Color(0x80000000), // ~0.50f
                            0.74f to Color(0x1A000000), // ~0.10f
                            1.0f to Color.Transparent,  // 0.0f
                        ),
                    ),
                )
                .onPreviewKeyEvent { event ->
                    val native = event.nativeKeyEvent
                    val isDismissKey = native.keyCode == KeyEvent.KEYCODE_DPAD_RIGHT ||
                        native.keyCode == KeyEvent.KEYCODE_DEL ||
                        native.keyCode == KeyEvent.KEYCODE_ESCAPE
                    if (!isDismissKey) return@onPreviewKeyEvent false
                    when (native.action) {
                        KeyEvent.ACTION_DOWN -> {
                            if (native.repeatCount == 0) {
                                pendingDismissKeyCode = native.keyCode
                            }
                            true
                        }
                        KeyEvent.ACTION_UP -> {
                            if (pendingDismissKeyCode == native.keyCode) {
                                pendingDismissKeyCode = null
                                onDismiss()
                            }
                            true
                        }
                        else -> true
                    }
                }
                .pointerInput(Unit) {
                    detectTapGestures { onDismiss() }
                },
        ) {
            Column(
                modifier = Modifier
                    .width(264.dp)
                    .fillMaxHeight()
                    .padding(
                        start = SidebarProfileRowStartX,
                        end = 24.dp,
                        top = SidebarProfileRowTopY,
                        bottom = TvSafeMarginY,
                    )
                    .focusGroup(),
            ) {
                // Profile switcher row: avatar locked at (9 + 8 = 17.dp, 14 + 6 = 20.dp) -> ZERO teleport!
                val profInteraction = remember { MutableInteractionSource() }
                val profFocused by profInteraction.collectIsFocusedAsState()
                val profRingAlpha by animateFloatAsState(
                    targetValue = if (profFocused) 1f else 0f,
                    animationSpec = tween(140, easing = VelvetEaseOut),
                    label = "sidebarProfRing",
                )
                val openProfilesAction = {
                    onDismiss()
                    onOpenProfiles()
                }
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                    modifier = Modifier
                        .fillMaxWidth()
                        .focusRequester(profileRequester)
                        .focusProperties {
                            up = profileRequester
                            down = if (tabRequesters.isNotEmpty()) tabRequesters.first() else settingsRequester
                            left = FocusRequester.Cancel
                        }
                        .tvActivateOnOk(openProfilesAction)
                        .clickable(
                            interactionSource = profInteraction,
                            indication = null,
                            onClick = openProfilesAction,
                        )
                        .padding(horizontal = 8.dp, vertical = 6.dp),
                ) {
                    Box(
                        modifier = Modifier
                            .size(RailAvatarSize)
                            .then(
                                if (profRingAlpha > 0.01f) {
                                    Modifier.border(
                                        width = 2.dp,
                                        color = VelvetFg.copy(alpha = profRingAlpha),
                                        shape = RoundedCornerShape(FocusCornerRadius),
                                    )
                                } else {
                                    Modifier
                                },
                            ),
                    ) {
                        ProfileAvatarThumb(
                            activeProfile = activeProfile,
                            sizeDp = 34,
                            cornerDp = 9,
                        )
                    }
                    Column(modifier = Modifier.weight(1f)) {
                        Text(
                            text = activeProfile?.name ?: "Profile 1",
                            color = if (profFocused) VelvetFg else VelvetFg.copy(alpha = 0.86f),
                            fontSize = 14.sp,
                            fontWeight = if (profFocused) FontWeight.Bold else FontWeight.SemiBold,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                        Text(
                            text = strings.navSwitchProfile,
                            color = if (profFocused) VelvetSecondaryText else VelvetMuted.copy(alpha = 0.72f),
                            fontSize = 11.sp,
                            maxLines = 1,
                        )
                    }
                }

                Spacer(Modifier.height(16.dp))

                Column(
                    verticalArrangement = Arrangement.spacedBy(SidebarItemSpacing + 2.dp),
                    modifier = Modifier
                        .weight(1f)
                        .fillMaxWidth(),
                ) {
                    mainTabs.forEachIndexed { idx, (tab, _, icon) ->
                        val isActive = tab == activeTab
                        val isAttachRequester = isActive ||
                            (activeMainIdx == -1 && activeTab != TvNavTab.Settings && idx == 0)
                        SidebarTextNavItem(
                            label = localizedTabLabel(tab, strings),
                            icon = icon,
                            isActive = isActive,
                            onClick = {
                                onDismiss()
                                onSelectTab(tab)
                            },
                            modifier = Modifier
                                .focusRequester(tabRequesters[idx])
                                .then(
                                    if (isAttachRequester) Modifier.focusRequester(activeItemRequester)
                                    else Modifier,
                                )
                                .focusProperties {
                                    up = if (idx == 0) profileRequester else tabRequesters[idx - 1]
                                    down = if (idx == mainTabs.lastIndex) settingsRequester else tabRequesters[idx + 1]
                                    left = FocusRequester.Cancel
                                },
                        )
                    }
                }

                // Settings anchored cleanly at bottom of sidebar (text-only highlight)
                val settingsActive = activeTab == TvNavTab.Settings
                SidebarTextNavItem(
                    label = strings.navSettings,
                    icon = VelvetIcons.Settings,
                    isActive = settingsActive,
                    onClick = {
                        onDismiss()
                        onSelectTab(TvNavTab.Settings)
                    },
                    modifier = Modifier
                        .focusRequester(settingsRequester)
                        .then(
                            if (settingsActive) Modifier.focusRequester(activeItemRequester)
                            else Modifier,
                        )
                        .focusProperties {
                            up = if (tabRequesters.isNotEmpty()) tabRequesters.last() else profileRequester
                            down = settingsRequester
                            left = FocusRequester.Cancel
                        },
                )
            }
        }
    }
}

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
private fun SidebarTextNavItem(
    label: String,
    icon: ImageVector,
    isActive: Boolean,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val interaction = remember { MutableInteractionSource() }
    val focused by interaction.collectIsFocusedAsState()
    val reduceMotion = LocalVelvetReduceMotion.current
    val animDuration = if (reduceMotion) 0 else 140
    val contentColor by animateColorAsState(
        targetValue = when {
            focused -> VelvetFg
            isActive -> VelvetFg.copy(alpha = 0.72f)
            else -> VelvetFg.copy(alpha = 0.44f)
        },
        animationSpec = tween(animDuration, easing = VelvetEaseOut),
        label = "sidebarItemColor",
    )
    val scale by animateFloatAsState(
        targetValue = if (focused) 1.05f else 1f,
        animationSpec = tween(animDuration, easing = VelvetEaseOut),
        label = "sidebarItemScale",
    )
    val shiftX by animateDpAsState(
        targetValue = if (focused) 4.dp else 0.dp,
        animationSpec = tween(animDuration, easing = VelvetEaseOut),
        label = "sidebarItemShiftX",
    )

    Row(
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(14.dp),
        modifier = modifier
            .fillMaxWidth()
            .height(SidebarItemHeight)
            .graphicsLayer {
                scaleX = scale
                scaleY = scale
                translationX = shiftX.toPx()
                transformOrigin = androidx.compose.ui.graphics.TransformOrigin(0f, 0.5f)
            }
            .tvActivateOnOk(onClick)
            .clickable(
                interactionSource = interaction,
                indication = null,
                onClick = onClick,
            )
            .padding(horizontal = 12.dp),
    ) {
        Image(
            imageVector = icon,
            contentDescription = null,
            modifier = Modifier.size(19.dp),
            colorFilter = ColorFilter.tint(contentColor),
        )
        Text(
            text = label,
            color = contentColor,
            fontSize = if (focused) 16.sp else 14.5.sp,
            fontWeight = when {
                focused -> FontWeight.Bold
                isActive -> FontWeight.SemiBold
                else -> FontWeight.Normal
            },
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
internal fun rememberHeroLockedBringIntoViewSpec(isLockedToTop: () -> Boolean): BringIntoViewSpec {
    val defaultSpec = LocalBringIntoViewSpec.current
    val currentLock by androidx.compose.runtime.rememberUpdatedState(isLockedToTop)
    return remember(defaultSpec) {
        object : BringIntoViewSpec {
            override fun calculateScrollDistance(
                offset: Float,
                size: Float,
                containerSize: Float,
            ): Float = if (currentLock()) {
                0f
            } else {
                defaultSpec.calculateScrollDistance(offset, size, containerSize)
            }
        }
    }
}

internal fun snapListToTop(
    scope: kotlinx.coroutines.CoroutineScope,
    listState: LazyListState,
    isStillLocked: () -> Boolean,
) {
    scope.launch {
        listState.scrollToItem(0, 0)
        withFrameNanos { }
        if (isStillLocked() && (listState.firstVisibleItemIndex > 0 || listState.firstVisibleItemScrollOffset > 0)) {
            listState.scrollToItem(0, 0)
        }
    }
}

@Composable
internal fun HeroDwellPreloadEffect(
    bridge: VelvetCoreBridge,
    hero: MediaItem?,
    playFocused: Boolean,
    dwellMs: Long = 600L,
) {
    var prevKey by remember { mutableStateOf<String?>(null) }
    val currentKey = hero?.let { bridge.makePreloadKey(it.mediaType, it.id) }
    LaunchedEffect(playFocused, currentKey) {
        if (!playFocused || hero == null) {
            if (prevKey != null) {
                bridge.cancelPreload()
                prevKey = null
            }
            return@LaunchedEffect
        }
        if (prevKey != null && prevKey != currentKey) {
            bridge.cancelPreload()
            prevKey = null
        }
        delay(dwellMs)
        prevKey = currentKey
        bridge.preloadMedia(
            mediaType = hero.mediaType,
            id = hero.id,
            title = hero.title,
        )
    }
}

@OptIn(ExperimentalTvMaterial3Api::class, ExperimentalFoundationApi::class)
@Composable
fun HomeScreen(
    bridge: VelvetCoreBridge,
    activeTab: TvNavTab = TvNavTab.Home,
    continueWatching: List<MediaItem> = emptyList(),
    activeProfile: TvProfile? = null,
    onSelectTab: (TvNavTab) -> Unit = {},
    onExpandNav: () -> Unit = {},
    onOpenDetail: (mediaType: String, id: Long) -> Unit,
    onPlayNow: (mediaType: String, id: Long) -> Unit = onOpenDetail,
    onContextMenu: (item: MediaItem, isContinueWatching: Boolean) -> Unit = { _, _ -> },
    onOpenSearch: () -> Unit = { onSelectTab(TvNavTab.Search) },
    sidebarOpen: Boolean = false,
    hasModalOverlay: Boolean = false,
    showTop10Row: Boolean = true,
    showImdbBadge: Boolean = true,
) {
    val strings = LocalTvStrings.current
    var feed by remember(activeTab) { mutableStateOf(TvBrowseFeedCache.homeTabFeeds[activeTab]) }
    var errorMessage by remember(activeTab) { mutableStateOf<String?>(null) }
    var isLoading by remember(activeTab) { mutableStateOf(TvBrowseFeedCache.homeTabFeeds[activeTab] == null) }
    val heroPlayRequester = remember { FocusRequester() }
    val listState = rememberLazyListState()
    val scope = rememberCoroutineScope()
    val rowsState = remember(activeTab) { androidx.compose.runtime.mutableStateListOf<PaginatedRowState>() }
    val cwArtworkCache = remember { mutableStateMapOf<String, String>() }
    val heroHasFocusState = remember(activeTab) { mutableStateOf(true) }
    var heroHasFocus by heroHasFocusState
    var heroPlayFocused by remember(activeTab) { mutableStateOf(false) }
    var heroInteractionTick by remember(activeTab) { mutableIntStateOf(0) }
    var didInitialFocus by remember(activeTab) { mutableStateOf(false) }

    RegisterPrimaryContentFocus(heroPlayRequester)

    // Hydrate Continue Watching entries saved with missing backdrop/poster URLs.
    LaunchedEffect(continueWatching, activeTab) {
        if (activeTab != TvNavTab.Home) return@LaunchedEffect
        continueWatching.forEach { entry ->
            val key = "${entry.mediaType}:${entry.id}"
            if (entry.backdropUrl.isNullOrBlank() && entry.posterUrl.isNullOrBlank() && !cwArtworkCache.containsKey(key)) {
                val fetched = runCatching {
                    val d = bridge.getMediaDetail(entry.mediaType, entry.id)
                    d.backdropUrl ?: d.posterUrl
                }.getOrNull()
                if (!fetched.isNullOrBlank()) {
                    cwArtworkCache[key] = fetched
                }
            }
        }
    }

    val hydratedContinueWatching = remember(continueWatching, cwArtworkCache.size) {
        continueWatching.map { entry ->
            if (entry.backdropUrl.isNullOrBlank() && entry.posterUrl.isNullOrBlank()) {
                val key = "${entry.mediaType}:${entry.id}"
                val art = cwArtworkCache[key]
                if (!art.isNullOrBlank()) entry.copy(backdropUrl = art) else entry
            } else {
                entry
            }
        }
    }

    // Keep hero locked cleanly at scroll == 0 whenever Play or More Info holds focus.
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

    LaunchedEffect(activeTab) {
        val cached = TvBrowseFeedCache.homeTabFeeds[activeTab]
        if (cached != null) {
            feed = cached
            isLoading = false
        } else if (feed == null) {
            isLoading = true
        }
        errorMessage = null
        try {
            val loaded = when (activeTab) {
                TvNavTab.TvShows -> bridge.getTvShowsFeed()
                TvNavTab.NewPopular -> bridge.getNewPopularFeed()
                else -> bridge.getHomeRowsFeed()
            }
            TvBrowseFeedCache.homeTabFeeds[activeTab] = loaded
            feed = loaded
        } catch (ce: CancellationException) {
            throw ce
        } catch (err: Exception) {
            if (feed == null) {
                errorMessage = err.message ?: "Failed to load Velvet feed"
            }
        } finally {
            isLoading = false
        }
    }

    val heroPool = remember(feed, activeTab) {
        val f = feed ?: return@remember emptyList()
        val raw = f.heroPool.ifEmpty {
            listOfNotNull(f.hero) + f.rows.take(3).flatMap { it.items.take(4) }
        }
        buildHeroPool(raw, "home_${activeTab.name}")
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

    LaunchedEffect(feed, activeTab, hydratedContinueWatching, showTop10Row, strings.continueWatching) {
        val f = feed ?: return@LaunchedEffect
        if (rowsState.isEmpty() || rowsState.all { it.isContinueWatching }) {
            rowsState.clear()
            rowsState.addAll(
                buildInitialPaginatedRows(
                    rows = f.rows,
                    saltPrefix = activeTab.name,
                    activeHero = heroPool.firstOrNull() ?: f.hero,
                    continueWatching = if (activeTab == TvNavTab.Home) hydratedContinueWatching else emptyList(),
                    showTop10Row = showTop10Row,
                    continueWatchingTitle = strings.continueWatching,
                ),
            )
        } else if (activeTab == TvNavTab.Home) {
            val cwIdx = rowsState.indexOfFirst { it.isContinueWatching }
            if (hydratedContinueWatching.isNotEmpty()) {
                val cwRow = PaginatedRowState(
                    title = strings.continueWatching,
                    sourceKey = null,
                    items = hydratedContinueWatching,
                    isContinueWatching = true,
                    exhausted = true,
                )
                if (cwIdx >= 0) rowsState[cwIdx] = cwRow else rowsState.add(0, cwRow)
            } else if (cwIdx >= 0) {
                rowsState.removeAt(cwIdx)
            }
        }
    }

    LaunchedEffect(feed != null, activeTab) {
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
                    Column(
                        horizontalAlignment = Alignment.CenterHorizontally,
                        modifier = Modifier
                            .clip(RoundedCornerShape(14.dp))
                            .background(VelvetSurface)
                            .padding(28.dp),
                    ) {
                        VelvetBrandWordmark()
                        Spacer(Modifier.height(10.dp))
                        Text(errorMessage.orEmpty(), color = VelvetMuted, fontSize = 13.sp)
                        Spacer(Modifier.height(16.dp))
                        VelvetPrimaryPill(label = strings.navSearch, icon = VelvetIcons.Search, onClick = onOpenSearch)
                    }
                }
            }

            feed != null -> {
                // Full 16:9 hero artwork rendered behind TvLazyColumn so initial frame is uncropped 16:9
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
                            item(key = "hero_spotlight_${activeTab.name}") {
                                CinemaHero(
                                    item = activeHero,
                                    eyebrow = when (activeTab) {
                                        TvNavTab.TvShows -> "SERIES"
                                        TvNavTab.NewPopular -> "NEW & POPULAR"
                                        else -> if (activeHero.mediaType == "tv") "SERIES" else "FILM"
                                    },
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
                            key = { idx, row -> "${activeTab.name}_${row.sourceKey ?: row.title}_$idx" },
                        ) { rowIdx, row ->
                            MediaPosterRail(
                                title = row.title,
                                items = row.items,
                                isContinueWatching = row.isContinueWatching,
                                isLoadingMore = row.isLoading,
                                onLoadMore = if (!row.sourceKey.isNullOrBlank() && !row.exhausted) {
                                    { applyPaginatedLoadMore(rowsState, rowIdx, bridge, scope) }
                                } else {
                                    null
                                },
                                onItemClick = { clicked -> onOpenDetail(clicked.mediaType, clicked.id) },
                                onItemLongClick = { clicked -> onContextMenu(clicked, row.isContinueWatching) },
                                onEdgeLeft = onExpandNav,
                            )
                        }
                    }
                }
            }
        }
    }
}

/**
 * Renders the hero artwork as a true full 16:9 composition behind the scrollable rows,
 * blending smoothly into #000000 at bottom and left edges without vertical half-cropping.
 * Alpha & subtle parallax are computed in graphicsLayer for zero recomposition during scroll.
 */
@Composable
internal fun FullHeroBackdropLayer(
    item: MediaItem,
    listState: LazyListState,
    modifier: Modifier = Modifier,
) {
    val canvasColor = surfaceCanvasColor(LocalVelvetSurfaceTheme.current)
    val reduceMotion = LocalVelvetReduceMotion.current
    val fadeDistancePx = with(LocalDensity.current) { 300.dp.toPx() }
    val scrollFade by remember(listState, fadeDistancePx) {
        derivedStateOf {
            when {
                listState.firstVisibleItemIndex > 0 -> 0f
                else -> (1f - listState.firstVisibleItemScrollOffset / fadeDistancePx).coerceIn(0f, 1f)
            }
        }
    }
    val parallaxY by remember(listState) {
        derivedStateOf {
            if (listState.firstVisibleItemIndex > 0) -60f
            else -(listState.firstVisibleItemScrollOffset * 0.14f).coerceAtMost(60f)
        }
    }

    Box(
        modifier = modifier
            .fillMaxSize()
            .graphicsLayer {
                alpha = scrollFade
                translationY = parallaxY
            },
    ) {
        Box(
            modifier = Modifier
                .fillMaxWidth()
                .aspectRatio(16f / 9f)
                .align(Alignment.TopCenter)
                .background(canvasColor),
        ) {
            Crossfade(
                targetState = item,
                animationSpec = tween(if (reduceMotion) 0 else 420, easing = VelvetEaseOut),
                label = "heroBackdropCrossfade",
                modifier = Modifier.fillMaxSize(),
            ) { current ->
                AsyncImage(
                    model = current.backdropUrl ?: current.posterUrl,
                    contentDescription = current.title,
                    contentScale = ContentScale.Crop,
                    alignment = Alignment.TopCenter,
                    modifier = Modifier.fillMaxSize(),
                )
            }

            // Left-to-right scrim keeping hero metadata crisp against canvas background
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .background(
                        Brush.horizontalGradient(
                            colorStops = arrayOf(
                                0.0f to canvasColor.copy(alpha = 0.62f),
                                0.30f to canvasColor.copy(alpha = 0.42f),
                                0.62f to canvasColor.copy(alpha = 0.12f),
                                1.0f to Color.Transparent,
                            ),
                        ),
                    ),
            )

            // Smooth vertical gradient blending seamlessly into canvas background at the bottom (subject-safe top)
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .background(
                        Brush.verticalGradient(
                            colorStops = arrayOf(
                                0.0f to canvasColor.copy(alpha = 0.42f),
                                0.22f to Color.Transparent,
                                0.56f to canvasColor.copy(alpha = 0.26f),
                                0.74f to canvasColor.copy(alpha = 0.76f),
                                0.90f to canvasColor,
                                1.0f to canvasColor,
                            ),
                        ),
                    ),
            )
        }
    }
}

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
internal fun CinemaHero(
    item: MediaItem,
    eyebrow: String,
    playFocusRequester: FocusRequester,
    onPlay: () -> Unit,
    onMoreInfo: () -> Unit,
    onExpandNav: () -> Unit,
    heroHeightDp: Int = 368,
    topContentPaddingDp: Int = 0,
    extraMetaLabel: String? = null,
    upFocusRequester: FocusRequester? = null,
    carouselIndex: Int = 0,
    carouselCount: Int = 1,
    showImdbBadge: Boolean = true,
    onHeroFocused: () -> Unit = {},
    onHeroFocusLost: () -> Unit = {},
    onPlayFocusChanged: (Boolean) -> Unit = {},
    logoFallbackLoader: (suspend (mediaType: String, id: Long) -> String?)? = null,
) {
    val strings = LocalTvStrings.current
    val reduceMotion = LocalVelvetReduceMotion.current
    val logoLoader = LocalVelvetLogoLoader.current ?: logoFallbackLoader
    var resolvedLogoUrl by remember(item.mediaType, item.id, item.logoUrl) {
        mutableStateOf(item.logoUrl?.takeIf { it.isNotBlank() })
    }
    var logoFailed by remember(item.mediaType, item.id) { mutableStateOf(false) }

    LaunchedEffect(item.mediaType, item.id, logoLoader) {
        if (resolvedLogoUrl.isNullOrBlank() && logoLoader != null) {
            val fetched = runCatching { logoLoader(item.mediaType, item.id) }.getOrNull()
            if (!fetched.isNullOrBlank()) {
                resolvedLogoUrl = fetched
            }
        }
    }

    val yearLabel = remember(item.year, item.releaseDate) {
        item.year?.takeIf { it.isNotBlank() } ?: item.releaseDate?.take(4)?.takeIf { it.length == 4 }
    }
    val ratingLabel = remember(item.rating) {
        if (item.rating > 0.1) String.format(Locale.US, "%.1f", item.rating) else null
    }
    val typeLabel = remember(item.mediaType, extraMetaLabel) {
        extraMetaLabel?.takeIf { it.isNotBlank() }
            ?: if (item.mediaType == "tv") "Series" else "Film"
    }
    val genresLabel = remember(item.genreIds) {
        item.genreIds.mapNotNull { TmdbGenreNames[it] }.distinct().take(2).joinToString(", ")
    }
    val boundedOverview = remember(item.overview) {
        truncateAtWordBoundary(item.overview, 138)
    }

    // Transparent foreground container so the full 16:9 FullHeroBackdropLayer shines uncropped behind
    Box(
        modifier = Modifier
            .fillMaxWidth()
            .height(heroHeightDp.dp),
    ) {
        // Bounded hero metadata block (<= 52% width at 960x540dp)
        Column(
            modifier = Modifier
                .fillMaxSize()
                .padding(
                    start = VelvetFullBleedStart,
                    end = TvSafeMarginX,
                    top = (TvSafeMarginY + topContentPaddingDp.dp),
                    bottom = 14.dp,
                ),
            verticalArrangement = Arrangement.Bottom,
        ) {
            Crossfade(
                targetState = item,
                animationSpec = tween(if (reduceMotion) 0 else 280, easing = VelvetEaseOut),
                label = "heroMetaCrossfade",
            ) { current ->
                val activeLogoUrl = if (current.mediaType == item.mediaType && current.id == item.id) {
                    resolvedLogoUrl.takeUnless { logoFailed }
                } else {
                    current.logoUrl?.takeIf { it.isNotBlank() }
                }
                Column {
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(7.dp),
                    ) {
                        Text(
                            text = "V",
                            color = VelvetRed,
                            fontSize = 13.sp,
                            fontWeight = FontWeight.Black,
                        )
                        Text(
                            text = eyebrow,
                            color = VelvetWarmWhite.copy(alpha = 0.84f),
                            fontSize = 10.sp,
                            fontWeight = FontWeight.SemiBold,
                            letterSpacing = 2.4.sp,
                            maxLines = 1,
                        )
                    }

                    Spacer(Modifier.height(6.dp))

                    Crossfade(
                        targetState = activeLogoUrl,
                        animationSpec = tween(if (reduceMotion) 0 else 180, easing = VelvetEaseOut),
                        label = "heroLogoFade",
                    ) { logoUrl ->
                        if (!logoUrl.isNullOrBlank()) {
                            AsyncImage(
                                model = logoUrl,
                                contentDescription = current.title,
                                contentScale = ContentScale.Fit,
                                alignment = Alignment.CenterStart,
                                onError = {
                                    if (current.mediaType == item.mediaType && current.id == item.id) {
                                        logoFailed = true
                                    }
                                },
                                modifier = Modifier
                                    .fillMaxWidth(0.46f)
                                    .height(68.dp),
                            )
                        } else {
                            Text(
                                text = current.title,
                                color = VelvetFg,
                                fontSize = 30.sp,
                                lineHeight = 34.sp,
                                fontWeight = FontWeight.ExtraBold,
                                letterSpacing = (-0.6).sp,
                                maxLines = 2,
                                overflow = TextOverflow.Ellipsis,
                                modifier = Modifier.fillMaxWidth(0.54f),
                            )
                        }
                    }

                    // Compact metadata line: Year · ★ Rating · Format/Runtime · Genres
                    Spacer(Modifier.height(7.dp))
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(6.dp),
                        modifier = Modifier.fillMaxWidth(0.56f),
                    ) {
                        var needsDot = false
                        val yLabel = current.year?.takeIf { it.isNotBlank() }
                            ?: current.releaseDate?.take(4)?.takeIf { it.length == 4 }
                            ?: yearLabel
                        val rLabel = if (current.rating > 0.1) String.format(Locale.US, "%.1f", current.rating) else ratingLabel
                        val tLabel = extraMetaLabel?.takeIf { it.isNotBlank() }
                            ?: if (current.mediaType == "tv") "Series" else "Film"
                        val gLabel = current.genreIds.mapNotNull { TmdbGenreNames[it] }.distinct().take(2).joinToString(", ")

                        if (!yLabel.isNullOrBlank()) {
                            Text(
                                text = yLabel,
                                color = VelvetSecondaryText,
                                fontSize = 12.sp,
                                fontWeight = FontWeight.Medium,
                                maxLines = 1,
                            )
                            needsDot = true
                        }
                        if (showImdbBadge && rLabel != null) {
                            if (needsDot) MetadataDot()
                            Text(
                                text = "★ $rLabel",
                                color = VelvetStar,
                                fontSize = 12.sp,
                                fontWeight = FontWeight.SemiBold,
                                maxLines = 1,
                            )
                            needsDot = true
                        }
                        if (tLabel.isNotBlank()) {
                            if (needsDot) MetadataDot()
                            Text(
                                text = tLabel,
                                color = VelvetSecondaryText,
                                fontSize = 12.sp,
                                fontWeight = FontWeight.Medium,
                                maxLines = 1,
                            )
                            needsDot = true
                        }
                        if (gLabel.isNotBlank()) {
                            if (needsDot) MetadataDot()
                            Text(
                                text = gLabel,
                                color = VelvetMuted,
                                fontSize = 12.sp,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                    }

                    val ov = truncateAtWordBoundary(current.overview, 138).ifBlank { boundedOverview }
                    if (ov.isNotBlank()) {
                        Spacer(Modifier.height(7.dp))
                        Text(
                            text = ov,
                            color = VelvetWarmWhite.copy(alpha = 0.84f),
                            fontSize = 12.5.sp,
                            lineHeight = 17.5.sp,
                            maxLines = 2,
                            overflow = TextOverflow.Ellipsis,
                            modifier = Modifier.fillMaxWidth(0.52f),
                        )
                    }
                }
            }

            Spacer(Modifier.height(14.dp))

            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                var hadHeroFocus by remember { mutableStateOf(false) }
                Row(
                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    modifier = Modifier.onFocusChanged { state ->
                        if (state.hasFocus) {
                            hadHeroFocus = true
                            onHeroFocused()
                        } else if (hadHeroFocus) {
                            hadHeroFocus = false
                            onHeroFocusLost()
                        }
                    },
                ) {
                    VelvetPrimaryPill(
                        label = strings.heroPlay,
                        icon = VelvetIcons.Play,
                        onClick = onPlay,
                        modifier = Modifier
                            .focusRequester(playFocusRequester)
                            .onFocusChanged { state ->
                                if (state.isFocused) {
                                    hadHeroFocus = true
                                    onHeroFocused()
                                }
                                onPlayFocusChanged(state.isFocused)
                            }
                            .then(
                                if (upFocusRequester != null) {
                                    Modifier.focusProperties { up = upFocusRequester }
                                } else {
                                    Modifier.clampDpadUp()
                                },
                            )
                            .onPreviewKeyEvent { event ->
                                val native = event.nativeKeyEvent
                                if (native.action == KeyEvent.ACTION_DOWN && native.keyCode == KeyEvent.KEYCODE_DPAD_LEFT) {
                                    onExpandNav()
                                    true
                                } else {
                                    false
                                }
                            },
                    )
                    VelvetSecondaryPill(
                        label = strings.heroMoreInfo,
                        icon = VelvetIcons.Info,
                        onClick = onMoreInfo,
                        modifier = Modifier
                            .onFocusChanged { state ->
                                if (state.isFocused) {
                                    hadHeroFocus = true
                                    onHeroFocused()
                                }
                            }
                            .then(
                                if (upFocusRequester != null) {
                                    Modifier.focusProperties { up = upFocusRequester }
                                } else {
                                    Modifier.clampDpadUp()
                                },
                            ),
                    )
                }

                // Subtle hero carousel indicator dots (non-focusable)
                if (carouselCount > 1) {
                    Row(
                        horizontalArrangement = Arrangement.spacedBy(5.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        repeat(carouselCount.coerceAtMost(8)) { idx ->
                            val active = idx == (carouselIndex % carouselCount.coerceAtMost(8))
                            val dotWidth by animateDpAsState(
                                targetValue = if (active) 16.dp else 5.dp,
                                animationSpec = tween(if (reduceMotion) 0 else 220, easing = VelvetEaseOut),
                                label = "heroDotWidth",
                            )
                            Box(
                                modifier = Modifier
                                    .width(dotWidth)
                                    .height(4.dp)
                                    .clip(CircleShape)
                                    .background(if (active) VelvetFg else VelvetFg.copy(alpha = 0.30f)),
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
private fun MetadataDot() {
    Text(
        text = "·",
        color = VelvetMuted.copy(alpha = 0.72f),
        fontSize = 12.sp,
        fontWeight = FontWeight.Bold,
    )
}

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
internal fun MediaPosterRail(
    title: String,
    items: List<MediaItem>,
    isContinueWatching: Boolean = false,
    isLoadingMore: Boolean = false,
    onLoadMore: (() -> Unit)? = null,
    onItemFocused: (MediaItem) -> Unit = {},
    onItemClick: (MediaItem) -> Unit,
    onItemLongClick: (MediaItem) -> Unit = {},
    onEdgeLeft: () -> Unit = {},
) {
    val canvasColor = surfaceCanvasColor(LocalVelvetSurfaceTheme.current)
    val rowListState = rememberTvLazyListState()

    // Trigger next-page prefetch when scrolling close to the tail (within ~3 cards of end)
    if (onLoadMore != null) {
        val nearEnd by remember(rowListState, items.size) {
            derivedStateOf {
                val lastVisible = rowListState.layoutInfo.visibleItemsInfo.lastOrNull()?.index ?: -1
                items.isNotEmpty() && lastVisible >= (items.size - 3).coerceAtLeast(0)
            }
        }
        LaunchedEffect(nearEnd, items.size) {
            if (nearEnd) onLoadMore()
        }
    }

    Column(
        modifier = Modifier.fillMaxWidth(),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Text(
            text = title,
            color = VelvetFg,
            fontSize = 16.sp,
            fontWeight = FontWeight.SemiBold,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.padding(start = VelvetFullBleedStart, end = TvSafeMarginX),
        )

        Box(modifier = Modifier.fillMaxWidth()) {
            TvLazyRow(
                state = rowListState,
                contentPadding = PaddingValues(start = VelvetFullBleedStart, end = 64.dp, top = 10.dp, bottom = 10.dp),
                horizontalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                itemsIndexed(items, key = { idx, item -> "${title}_${item.mediaType}_${item.id}_$idx" }) { index, item ->
                    val isFirst = index == 0
                    VelvetMediaCard(
                        imageUrl = item.backdropUrl ?: item.posterUrl,
                        title = item.title,
                        width = TvRowCardWidth,
                        height = TvRowCardHeight,
                        mediaType = item.mediaType,
                        mediaId = item.id,
                        logoUrl = item.logoUrl,
                        showTitleOverlay = true,
                        showBottomScrim = true,
                        onClick = { onItemClick(item) },
                        onLongClick = { onItemLongClick(item) },
                        modifier = Modifier
                            .onFocusChanged { state ->
                                if (state.isFocused) {
                                    onItemFocused(item)
                                    if (onLoadMore != null && index >= (items.size - 3).coerceAtLeast(0)) {
                                        onLoadMore()
                                    }
                                }
                            }
                            .then(
                                if (isFirst) {
                                    Modifier.onPreviewKeyEvent { event ->
                                        val native = event.nativeKeyEvent
                                        if (native.action == KeyEvent.ACTION_DOWN && native.keyCode == KeyEvent.KEYCODE_DPAD_LEFT) {
                                            onExpandNavOrConsume(onEdgeLeft)
                                            true
                                        } else {
                                            false
                                        }
                                    }
                                } else {
                                    Modifier
                                },
                            ),
                        overlayContent = if (isContinueWatching) {
                            {
                                Box(
                                    modifier = Modifier
                                        .align(Alignment.BottomStart)
                                        .fillMaxWidth()
                                        .height(3.dp)
                                        .background(Color(0x55FFFFFF)),
                                ) {
                                    Box(
                                        modifier = Modifier
                                            .fillMaxWidth(0.45f)
                                            .height(3.dp)
                                            .background(VelvetRed),
                                    )
                                }
                            }
                        } else {
                            null
                        },
                    )
                }

                if (isLoadingMore) {
                    item(key = "${title}_loading_more") {
                        VelvetSkeletonBox(
                            cornerRadius = FocusCornerRadius,
                            modifier = Modifier
                                .width(TvRowCardWidth)
                                .height(TvRowCardHeight),
                        )
                    }
                }
            }

            // Clean right-edge horizontal fade gradient so partially visible cards never clip harshly mid-character
            Box(
                modifier = Modifier
                    .align(Alignment.CenterEnd)
                    .width(56.dp)
                    .height(TvRowCardHeight + 24.dp)
                    .background(
                        Brush.horizontalGradient(
                            colorStops = arrayOf(
                                0.0f to Color.Transparent,
                                0.65f to canvasColor.copy(alpha = 0.78f),
                                1.0f to canvasColor,
                            ),
                        ),
                    ),
            )
        }
    }
}

private inline fun onExpandNavOrConsume(onEdgeLeft: () -> Unit) {
    onEdgeLeft()
}

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
fun PosterCard(
    item: MediaItem,
    onClick: () -> Unit,
    onLongClick: (() -> Unit)? = null,
) {
    val cardTitle = remember(item.title) { truncateAtWordBoundary(item.title, 24) }
    VelvetMediaCard(
        imageUrl = item.posterUrl ?: item.backdropUrl,
        title = item.title,
        width = 148.dp,
        height = 216.dp,
        showBottomScrim = true,
        onClick = onClick,
        onLongClick = onLongClick,
        overlayContent = {
            Text(
                text = cardTitle,
                color = VelvetFg,
                fontSize = 11.5.sp,
                fontWeight = FontWeight.Medium,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier
                    .align(Alignment.BottomStart)
                    .padding(horizontal = 8.dp, vertical = 7.dp),
            )
        },
    )
}

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
fun VelvetBrandWordmark() {
    Row(
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Text(
            text = "V",
            color = VelvetRed,
            fontSize = 20.sp,
            fontWeight = FontWeight.Black,
        )
        Text(
            text = "VELVET",
            color = VelvetFg,
            fontSize = 19.sp,
            fontWeight = FontWeight.ExtraBold,
            letterSpacing = 4.sp,
        )
    }
}
