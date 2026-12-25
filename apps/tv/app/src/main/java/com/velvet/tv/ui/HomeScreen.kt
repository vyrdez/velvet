package com.velvet.tv.ui

import android.view.KeyEvent
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.focusGroup
import androidx.compose.foundation.focusable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsFocusedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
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
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.tv.foundation.lazy.list.TvLazyColumn
import androidx.tv.foundation.lazy.list.TvLazyRow
import androidx.tv.foundation.lazy.list.items
import androidx.tv.material3.ExperimentalTvMaterial3Api
import androidx.tv.material3.Text
import coil.compose.AsyncImage
import com.velvet.tv.data.TvAvatarCatalog
import com.velvet.tv.data.VelvetCoreBridge
import com.velvet.tv.model.HomeFeed
import com.velvet.tv.model.MediaItem
import com.velvet.tv.model.TvNavTab
import com.velvet.tv.model.TvProfile
import com.velvet.tv.theme.PillRadius
import com.velvet.tv.theme.VelvetActivePillFill
import com.velvet.tv.theme.VelvetEaseOut
import com.velvet.tv.theme.VelvetFg
import com.velvet.tv.theme.VelvetFocusPillFill
import com.velvet.tv.theme.VelvetGlassSubtle
import com.velvet.tv.theme.VelvetMuted
import com.velvet.tv.theme.VelvetPureBlack
import com.velvet.tv.theme.VelvetRed
import com.velvet.tv.theme.VelvetSurface
import com.velvet.tv.theme.VelvetWarmWhite
import com.velvet.tv.ui.components.VelvetIcons
import com.velvet.tv.ui.components.VelvetMediaCard
import com.velvet.tv.ui.components.VelvetPrimaryPill
import com.velvet.tv.ui.components.VelvetSecondaryPill
import com.velvet.tv.ui.components.VelvetSkeletonHero
import com.velvet.tv.ui.components.VelvetSkeletonRow
import com.velvet.tv.ui.components.VelvetSlidingPillHighlight
import com.velvet.tv.ui.components.VelvetSlidingRailIndicator
import com.velvet.tv.ui.components.velvetGlassBackground

internal val VelvetContentStart = 24.dp

val VelvetRemoteHintDefaults: List<Pair<String, String>> = listOf(
    "OK" to "Open",
    "Hold OK" to "Options",
    "←" to "Menu",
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

private val RailItemHeight = 40.dp
private val RailItemSpacing = 6.dp
private val SidebarItemHeight = 44.dp
private val SidebarItemSpacing = 4.dp

@Composable
private fun ProfileAvatarThumb(
    activeProfile: TvProfile?,
    sizeDp: Int,
    cornerDp: Int = 7,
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
) {
    val visibleTabs = remember(showAnimeTab) {
        if (showAnimeTab) RailTabs else RailTabs.filter { it.first != TvNavTab.Anime }
    }
    val activeIdx = remember(visibleTabs, activeTab) {
        visibleTabs.indexOfFirst { it.first == activeTab }.coerceAtLeast(0)
    }
    var focusedIdx by remember { mutableIntStateOf(-1) }
    val indicatorIdx = if (focusedIdx in visibleTabs.indices) focusedIdx else activeIdx
    val targetOffsetY = (RailItemHeight + RailItemSpacing) * indicatorIdx

    Box(
        modifier = modifier
            .width(68.dp)
            .fillMaxHeight()
            .background(
                Brush.horizontalGradient(
                    colorStops = arrayOf(
                        0.0f to VelvetPureBlack.copy(alpha = 0.88f),
                        0.78f to VelvetPureBlack.copy(alpha = 0.62f),
                        1.0f to VelvetPureBlack.copy(alpha = 0.08f),
                    ),
                ),
            ),
    ) {
        Column(
            modifier = Modifier
                .fillMaxHeight()
                .fillMaxWidth()
                .padding(vertical = 26.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            Spacer(Modifier.weight(1f))

            // Sliding translucent white pill glides smoothly across rail icons (zero red underline!)
            Box(
                modifier = Modifier
                    .width(44.dp)
                    .focusGroup(),
            ) {
                VelvetSlidingRailIndicator(
                    targetOffsetY = targetOffsetY,
                    itemHeight = RailItemHeight,
                    isExpanded = false,
                    cornerRadius = PillRadius,
                    color = if (focusedIdx in visibleTabs.indices) VelvetFocusPillFill else VelvetActivePillFill,
                    modifier = Modifier.fillMaxWidth(),
                )

                Column(
                    horizontalAlignment = Alignment.CenterHorizontally,
                    verticalArrangement = Arrangement.spacedBy(RailItemSpacing),
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    visibleTabs.forEachIndexed { idx, (tab, label, icon) ->
                        val isActive = tab == activeTab
                        val interaction = remember { MutableInteractionSource() }
                        val focused by interaction.collectIsFocusedAsState()
                        Box(
                            contentAlignment = Alignment.Center,
                            modifier = Modifier
                                .size(width = 44.dp, height = RailItemHeight)
                                .clip(RoundedCornerShape(PillRadius))
                                .onFocusChanged { state ->
                                    if (state.isFocused) {
                                        focusedIdx = idx
                                    } else if (focusedIdx == idx) {
                                        focusedIdx = -1
                                    }
                                }
                                .onPreviewKeyEvent { event ->
                                    val native = event.nativeKeyEvent
                                    if (native.action == KeyEvent.ACTION_DOWN) {
                                        when (native.keyCode) {
                                            KeyEvent.KEYCODE_DPAD_RIGHT -> {
                                                onEnterContent()
                                                true
                                            }
                                            KeyEvent.KEYCODE_DPAD_LEFT -> {
                                                onExpandNav()
                                                true
                                            }
                                            else -> false
                                        }
                                    } else {
                                        false
                                    }
                                }
                                .focusable(interactionSource = interaction)
                                .clickable(interactionSource = interaction, indication = null) {
                                    onSelectTab(tab)
                                },
                        ) {
                            Image(
                                imageVector = icon,
                                contentDescription = label,
                                modifier = Modifier.size(20.dp),
                                colorFilter = ColorFilter.tint(
                                    if (isActive || focused) VelvetFg else VelvetFg.copy(alpha = 0.54f),
                                ),
                            )
                        }
                    }
                }
            }

            Spacer(Modifier.weight(1f))

            // Real PC Studio profile avatar at bottom of rail
            val avatarInteraction = remember { MutableInteractionSource() }
            val avatarFocused by avatarInteraction.collectIsFocusedAsState()
            ProfileAvatarThumb(
                activeProfile = activeProfile,
                sizeDp = 30,
                cornerDp = 8,
                modifier = Modifier
                    .then(
                        if (avatarFocused) Modifier.border(1.5.dp, VelvetFg.copy(alpha = 0.85f), RoundedCornerShape(8.dp))
                        else Modifier,
                    )
                    .focusable(interactionSource = avatarInteraction)
                    .clickable(interactionSource = avatarInteraction, indication = null, onClick = onExpandNav),
            )
        }
    }
}

@OptIn(ExperimentalTvMaterial3Api::class)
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
    val mainTabs = remember(showAnimeTab) {
        RailTabs.filter { it.first != TvNavTab.Settings && (showAnimeTab || it.first != TvNavTab.Anime) }
    }
    val activeMainIdx = remember(mainTabs, activeTab) {
        mainTabs.indexOfFirst { it.first == activeTab }
    }
    var focusedMainIdx by remember { mutableIntStateOf(-1) }
    val internalRequester = remember { FocusRequester() }
    val activeItemRequester = initialFocusRequester ?: internalRequester

    LaunchedEffect(visible) {
        if (visible) {
            focusedMainIdx = activeMainIdx
            withFrameNanos { }
            runCatching { activeItemRequester.requestFocus() }
        } else {
            focusedMainIdx = -1
        }
    }

    AnimatedVisibility(
        visible = visible,
        enter = fadeIn(tween(180, easing = VelvetEaseOut)) +
            slideInHorizontally(tween(220, easing = VelvetEaseOut)) { -it / 4 },
        exit = fadeOut(tween(130)) +
            slideOutHorizontally(tween(150)) { -it / 4 },
        modifier = modifier.fillMaxSize(),
    ) {
        Box(
            modifier = Modifier
                .fillMaxSize()
                .background(
                    Brush.horizontalGradient(
                        colorStops = arrayOf(
                            0.0f to Color(0xD8000000),
                            0.28f to Color(0xB8000000),
                            0.46f to Color(0x52000000),
                            1.0f to Color.Transparent,
                        ),
                    ),
                )
                .onPreviewKeyEvent { event ->
                    val native = event.nativeKeyEvent
                    if (native.action == KeyEvent.ACTION_DOWN &&
                        (native.keyCode == KeyEvent.KEYCODE_DPAD_RIGHT || native.keyCode == KeyEvent.KEYCODE_BACK)
                    ) {
                        onDismiss()
                        true
                    } else {
                        false
                    }
                }
                .clickable(
                    interactionSource = remember { MutableInteractionSource() },
                    indication = null,
                    onClick = onDismiss,
                ),
        ) {
            Box(
                modifier = Modifier
                    .width(276.dp)
                    .fillMaxHeight()
                    .clickable(
                        interactionSource = remember { MutableInteractionSource() },
                        indication = null,
                        onClick = {},
                    ),
            ) {
                // Separate blurred frosted glass backing layer so text stays razor sharp
                Box(
                    modifier = Modifier
                        .matchParentSize()
                        .velvetGlassBackground(cornerRadius = 0.dp, alpha = 0.12f, blurDp = 26.dp)
                        .background(
                            Brush.horizontalGradient(
                                colorStops = arrayOf(
                                    0.0f to Color(0xC808080B),
                                    0.86f to Color(0x9C08080B),
                                    1.0f to Color(0x4008080B),
                                ),
                            ),
                        ),
                )

                Column(
                    modifier = Modifier
                        .fillMaxSize()
                        .padding(horizontal = 20.dp, vertical = 24.dp)
                        .focusGroup(),
                ) {
                    // Profile switcher header with real PC Studio avatar
                    val profInteraction = remember { MutableInteractionSource() }
                    val profFocused by profInteraction.collectIsFocusedAsState()
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(12.dp),
                        modifier = Modifier
                            .fillMaxWidth()
                            .clip(RoundedCornerShape(12.dp))
                            .background(if (profFocused) VelvetFocusPillFill else VelvetGlassSubtle)
                            .focusable(interactionSource = profInteraction)
                            .clickable(interactionSource = profInteraction, indication = null) {
                                onDismiss()
                                onOpenProfiles()
                            }
                            .padding(horizontal = 12.dp, vertical = 10.dp),
                    ) {
                        ProfileAvatarThumb(
                            activeProfile = activeProfile,
                            sizeDp = 36,
                            cornerDp = 8,
                        )
                        Column(modifier = Modifier.weight(1f)) {
                            Text(
                                text = activeProfile?.name ?: "Profile 1",
                                color = VelvetFg,
                                fontSize = 14.sp,
                                fontWeight = FontWeight.SemiBold,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                            Text(
                                text = "Switch profile",
                                color = VelvetMuted,
                                fontSize = 11.sp,
                                maxLines = 1,
                            )
                        }
                    }

                    Spacer(Modifier.height(22.dp))

                    // Sliding translucent white pill glides smoothly behind focused/active item (NO red strip!)
                    val highlightIdx = if (focusedMainIdx in mainTabs.indices) focusedMainIdx else activeMainIdx
                    Box(modifier = Modifier.weight(1f).fillMaxWidth()) {
                        if (highlightIdx in mainTabs.indices) {
                            VelvetSlidingPillHighlight(
                                targetOffsetY = (SidebarItemHeight + SidebarItemSpacing) * highlightIdx,
                                itemHeight = SidebarItemHeight,
                                cornerRadius = 12.dp,
                                color = if (focusedMainIdx in mainTabs.indices) VelvetFocusPillFill else VelvetActivePillFill,
                                modifier = Modifier.fillMaxWidth(),
                            )
                        }

                        Column(
                            verticalArrangement = Arrangement.spacedBy(SidebarItemSpacing),
                            modifier = Modifier.fillMaxWidth(),
                        ) {
                            mainTabs.forEachIndexed { idx, (tab, label, icon) ->
                                val isActive = tab == activeTab
                                val isAttachRequester = isActive || (activeMainIdx == -1 && activeTab != TvNavTab.Settings && idx == 0)
                                SidebarNavItem(
                                    label = label,
                                    icon = icon,
                                    isActive = isActive,
                                    onFocusChanged = { focused ->
                                        if (focused) focusedMainIdx = idx
                                        else if (focusedMainIdx == idx) focusedMainIdx = -1
                                    },
                                    modifier = if (isAttachRequester) Modifier.focusRequester(activeItemRequester) else Modifier,
                                    onClick = {
                                        onDismiss()
                                        onSelectTab(tab)
                                    },
                                )
                            }
                        }
                    }

                    // Settings anchored at bottom
                    val settingsActive = activeTab == TvNavTab.Settings
                    val settingsInteraction = remember { MutableInteractionSource() }
                    val settingsFocused by settingsInteraction.collectIsFocusedAsState()
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(14.dp),
                        modifier = Modifier
                            .fillMaxWidth()
                            .height(SidebarItemHeight)
                            .clip(RoundedCornerShape(12.dp))
                            .background(
                                when {
                                    settingsFocused -> VelvetFocusPillFill
                                    settingsActive -> VelvetActivePillFill
                                    else -> Color.Transparent
                                },
                            )
                            .then(if (settingsActive) Modifier.focusRequester(activeItemRequester) else Modifier)
                            .onFocusChanged { if (it.isFocused) focusedMainIdx = -1 }
                            .focusable(interactionSource = settingsInteraction)
                            .clickable(interactionSource = settingsInteraction, indication = null) {
                                onDismiss()
                                onSelectTab(TvNavTab.Settings)
                            }
                            .padding(horizontal = 14.dp),
                    ) {
                        Image(
                            imageVector = VelvetIcons.Settings,
                            contentDescription = null,
                            modifier = Modifier.size(20.dp),
                            colorFilter = ColorFilter.tint(if (settingsActive || settingsFocused) VelvetFg else VelvetMuted),
                        )
                        Text(
                            text = "Settings",
                            color = if (settingsActive || settingsFocused) VelvetFg else VelvetMuted,
                            fontSize = 15.sp,
                            fontWeight = if (settingsActive || settingsFocused) FontWeight.SemiBold else FontWeight.Normal,
                            maxLines = 1,
                        )
                    }
                }
            }
        }
    }
}

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
private fun SidebarNavItem(
    label: String,
    icon: ImageVector,
    isActive: Boolean,
    onFocusChanged: (Boolean) -> Unit,
    modifier: Modifier = Modifier,
    onClick: () -> Unit,
) {
    val interaction = remember { MutableInteractionSource() }
    val focused by interaction.collectIsFocusedAsState()
    Row(
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(14.dp),
        modifier = modifier
            .fillMaxWidth()
            .height(SidebarItemHeight)
            .clip(RoundedCornerShape(12.dp))
            .onFocusChanged { onFocusChanged(it.isFocused) }
            .focusable(interactionSource = interaction)
            .clickable(interactionSource = interaction, indication = null, onClick = onClick)
            .padding(horizontal = 14.dp),
    ) {
        Image(
            imageVector = icon,
            contentDescription = null,
            modifier = Modifier.size(20.dp),
            colorFilter = ColorFilter.tint(if (isActive || focused) VelvetFg else VelvetMuted),
        )
        Text(
            text = label,
            color = if (isActive || focused) VelvetFg else VelvetMuted,
            fontSize = 15.sp,
            fontWeight = if (isActive || focused) FontWeight.SemiBold else FontWeight.Normal,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

@OptIn(ExperimentalTvMaterial3Api::class)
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
) {
    var feed by remember { mutableStateOf<HomeFeed?>(null) }
    var errorMessage by remember { mutableStateOf<String?>(null) }
    var isLoading by remember { mutableStateOf(true) }
    var spotlightItem by remember { mutableStateOf<MediaItem?>(null) }
    val heroPlayRequester = remember { FocusRequester() }

    LaunchedEffect(activeTab) {
        if (feed == null) isLoading = true
        errorMessage = null
        runCatching { bridge.getHomeFeed() }
            .onSuccess { loaded ->
                feed = loaded
                spotlightItem = when (activeTab) {
                    TvNavTab.TvShows -> loaded.trendingTv.firstOrNull() ?: loaded.hero
                    TvNavTab.NewPopular -> loaded.nowPlaying.firstOrNull() ?: loaded.trendingAll.firstOrNull() ?: loaded.hero
                    else -> loaded.hero ?: loaded.trendingAll.firstOrNull()
                }
            }
            .onFailure { err ->
                if (feed == null) {
                    errorMessage = err.message ?: "Failed to load Velvet feed"
                }
            }
        isLoading = false
    }

    LaunchedEffect(feed != null) {
        if (feed != null) {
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
                    verticalArrangement = Arrangement.spacedBy(22.dp),
                ) {
                    VelvetSkeletonHero(height = 440.dp)
                    VelvetSkeletonRow(
                        cardWidth = 248.dp,
                        cardHeight = 140.dp,
                        count = 5,
                        modifier = Modifier.padding(start = VelvetContentStart),
                    )
                    VelvetSkeletonRow(
                        cardWidth = 248.dp,
                        cardHeight = 140.dp,
                        count = 5,
                        modifier = Modifier.padding(start = VelvetContentStart),
                    )
                }
            }

            errorMessage != null && feed == null -> {
                Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                    Column(
                        horizontalAlignment = Alignment.CenterHorizontally,
                        modifier = Modifier
                            .clip(RoundedCornerShape(16.dp))
                            .background(VelvetSurface)
                            .padding(32.dp),
                    ) {
                        VelvetBrandWordmark()
                        Spacer(Modifier.height(10.dp))
                        Text(errorMessage.orEmpty(), color = VelvetMuted, fontSize = 14.sp)
                        Spacer(Modifier.height(18.dp))
                        VelvetPrimaryPill(label = "Open Search", icon = VelvetIcons.Search, onClick = onOpenSearch)
                    }
                }
            }

            feed != null -> {
                val homeFeed = feed!!
                val activeHero = spotlightItem ?: homeFeed.hero

                TvLazyColumn(
                    modifier = Modifier.fillMaxSize(),
                    contentPadding = PaddingValues(bottom = 48.dp),
                    verticalArrangement = Arrangement.spacedBy(22.dp),
                ) {
                    if (activeHero != null) {
                        item(key = "hero_spotlight") {
                            CinemaHero(
                                item = activeHero,
                                eyebrow = if (activeHero.mediaType == "tv") "SERIES" else "FILM",
                                playFocusRequester = heroPlayRequester,
                                onPlay = { onPlayNow(activeHero.mediaType, activeHero.id) },
                                onMoreInfo = { onOpenDetail(activeHero.mediaType, activeHero.id) },
                                onExpandNav = onExpandNav,
                            )
                        }
                    }

                    val rails: List<Triple<String, List<MediaItem>, Boolean>> = buildList {
                        if (activeTab == TvNavTab.Home && continueWatching.isNotEmpty()) {
                            add(Triple("Continue Watching", continueWatching, true))
                        }
                        when (activeTab) {
                            TvNavTab.TvShows -> {
                                add(Triple("Trending Series", homeFeed.trendingTv, false))
                                add(Triple("Top Rated Series", homeFeed.topRatedTv, false))
                            }
                            TvNavTab.NewPopular -> {
                                add(Triple("Now Playing", homeFeed.nowPlaying, false))
                                add(Triple("Trending Now", homeFeed.trendingAll, false))
                                add(Triple("Trending Series", homeFeed.trendingTv, false))
                            }
                            else -> {
                                add(Triple("Trending Now", homeFeed.trendingAll, false))
                                add(Triple("Trending Series", homeFeed.trendingTv, false))
                                add(Triple("Trending Movies", homeFeed.trendingMovies, false))
                                add(Triple("Top Rated Movies", homeFeed.topRatedMovies, false))
                                add(Triple("Top Rated Series", homeFeed.topRatedTv, false))
                                add(Triple("Now Playing", homeFeed.nowPlaying, false))
                            }
                        }
                    }.filter { it.second.isNotEmpty() }

                    items(rails, key = { it.first }) { (title, items, isCW) ->
                        MediaPosterRail(
                            title = title,
                            items = items,
                            isContinueWatching = isCW,
                            onItemFocused = { focused -> spotlightItem = focused },
                            onItemClick = { clicked -> onOpenDetail(clicked.mediaType, clicked.id) },
                            onItemLongClick = { clicked -> onContextMenu(clicked, isCW) },
                            onEdgeLeft = onExpandNav,
                        )
                    }
                }
            }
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
    heroHeightDp: Int = 446,
    topContentPaddingDp: Int = 0,
) {
    Box(
        modifier = Modifier
            .fillMaxWidth()
            .height(heroHeightDp.dp)
            .background(VelvetPureBlack),
    ) {
        AsyncImage(
            model = item.backdropUrl ?: item.posterUrl,
            contentDescription = item.title,
            contentScale = ContentScale.Crop,
            modifier = Modifier.fillMaxSize(),
        )

        // Left-to-right scrim fading cleanly to pure black
        Box(
            modifier = Modifier
                .fillMaxSize()
                .background(
                    Brush.horizontalGradient(
                        colorStops = arrayOf(
                            0.0f to VelvetPureBlack.copy(alpha = 0.92f),
                            0.38f to VelvetPureBlack.copy(alpha = 0.56f),
                            0.72f to VelvetPureBlack.copy(alpha = 0.12f),
                            1.0f to Color.Transparent,
                        ),
                    ),
                ),
        )

        // Top & bottom scrim fading cleanly to pure black
        Box(
            modifier = Modifier
                .fillMaxSize()
                .background(
                    Brush.verticalGradient(
                        colorStops = arrayOf(
                            0.0f to VelvetPureBlack.copy(alpha = 0.48f),
                            0.30f to Color.Transparent,
                            0.78f to VelvetPureBlack.copy(alpha = 0.78f),
                            1.0f to VelvetPureBlack,
                        ),
                    ),
                ),
        )

        // Hero metadata block clamped so titles/overviews never fill the screen
        Column(
            modifier = Modifier
                .fillMaxSize()
                .padding(start = VelvetContentStart, end = 44.dp, top = topContentPaddingDp.dp, bottom = 32.dp),
            verticalArrangement = Arrangement.Bottom,
        ) {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Text(
                    text = "V",
                    color = VelvetRed,
                    fontSize = 14.sp,
                    fontWeight = FontWeight.Black,
                )
                Text(
                    text = eyebrow,
                    color = VelvetWarmWhite.copy(alpha = 0.80f),
                    fontSize = 11.sp,
                    fontWeight = FontWeight.SemiBold,
                    letterSpacing = 2.6.sp,
                )
            }

            Spacer(Modifier.height(6.dp))

            Text(
                text = item.title,
                color = VelvetFg,
                fontSize = 38.sp,
                lineHeight = 42.sp,
                fontWeight = FontWeight.ExtraBold,
                letterSpacing = (-0.8).sp,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.widthIn(max = 560.dp),
            )

            if (item.overview.isNotBlank()) {
                Spacer(Modifier.height(10.dp))
                Text(
                    text = item.overview,
                    color = VelvetWarmWhite.copy(alpha = 0.82f),
                    fontSize = 14.sp,
                    lineHeight = 20.sp,
                    maxLines = 3,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.widthIn(max = 500.dp),
                )
            }

            Spacer(Modifier.height(18.dp))

            Row(
                horizontalArrangement = Arrangement.spacedBy(12.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                VelvetPrimaryPill(
                    label = "Play",
                    icon = VelvetIcons.Play,
                    onClick = onPlay,
                    modifier = Modifier
                        .focusRequester(playFocusRequester)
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
                    label = "More Info",
                    icon = VelvetIcons.Info,
                    onClick = onMoreInfo,
                )
            }
        }
    }
}

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
internal fun MediaPosterRail(
    title: String,
    items: List<MediaItem>,
    isContinueWatching: Boolean = false,
    onItemFocused: (MediaItem) -> Unit = {},
    onItemClick: (MediaItem) -> Unit,
    onItemLongClick: (MediaItem) -> Unit = {},
    onEdgeLeft: () -> Unit = {},
) {
    Column(
        modifier = Modifier.fillMaxWidth(),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Text(
            text = title,
            color = VelvetFg,
            fontSize = 18.sp,
            fontWeight = FontWeight.SemiBold,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.padding(start = VelvetContentStart),
        )

        TvLazyRow(
            contentPadding = PaddingValues(start = VelvetContentStart, end = 44.dp, top = 4.dp, bottom = 6.dp),
            horizontalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            items(items, key = { "${title}_${it.mediaType}_${it.id}" }) { item ->
                val isFirst = item == items.firstOrNull()
                VelvetMediaCard(
                    imageUrl = item.backdropUrl ?: item.posterUrl,
                    title = item.title,
                    width = 248.dp,
                    height = 140.dp,
                    onClick = { onItemClick(item) },
                    onLongClick = { onItemLongClick(item) },
                    modifier = Modifier
                        .onFocusChanged { state ->
                            if (state.isFocused) onItemFocused(item)
                        }
                        .then(
                            if (isFirst) {
                                Modifier.onPreviewKeyEvent { event ->
                                    val native = event.nativeKeyEvent
                                    if (native.action == KeyEvent.ACTION_DOWN && native.keyCode == KeyEvent.KEYCODE_DPAD_LEFT) {
                                        onEdgeLeft()
                                        true
                                    } else {
                                        false
                                    }
                                }
                            } else {
                                Modifier
                            },
                        ),
                    overlayContent = {
                        Box(
                            modifier = Modifier
                                .fillMaxSize()
                                .background(
                                    Brush.verticalGradient(
                                        colorStops = arrayOf(
                                            0.52f to Color.Transparent,
                                            1.0f to Color.Black.copy(alpha = 0.85f),
                                        ),
                                    ),
                                ),
                        )
                        Text(
                            text = item.title,
                            color = VelvetFg,
                            fontSize = 12.sp,
                            fontWeight = FontWeight.Medium,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                            modifier = Modifier
                                .align(Alignment.BottomStart)
                                .padding(horizontal = 10.dp, vertical = if (isContinueWatching) 12.dp else 8.dp),
                        )
                        if (isContinueWatching) {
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
                    },
                )
            }
        }
    }
}

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
fun PosterCard(
    item: MediaItem,
    onClick: () -> Unit,
    onLongClick: (() -> Unit)? = null,
) {
    VelvetMediaCard(
        imageUrl = item.posterUrl ?: item.backdropUrl,
        title = item.title,
        width = 160.dp,
        height = 236.dp,
        onClick = onClick,
        onLongClick = onLongClick,
        overlayContent = {
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .background(
                        Brush.verticalGradient(
                            colorStops = arrayOf(
                                0.65f to Color.Transparent,
                                1.0f to Color.Black.copy(alpha = 0.85f),
                            ),
                        ),
                    ),
            )
            Text(
                text = item.title,
                color = VelvetFg,
                fontSize = 12.sp,
                fontWeight = FontWeight.Medium,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier
                    .align(Alignment.BottomStart)
                    .padding(8.dp),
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
