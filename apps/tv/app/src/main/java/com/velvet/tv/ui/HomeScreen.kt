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
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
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
import com.velvet.tv.data.VelvetCoreBridge
import com.velvet.tv.model.HomeFeed
import com.velvet.tv.model.MediaItem
import com.velvet.tv.model.TvNavTab
import com.velvet.tv.model.TvProfile
import com.velvet.tv.theme.CardRadius
import com.velvet.tv.theme.PillRadius
import com.velvet.tv.theme.VelvetEaseOut
import com.velvet.tv.theme.VelvetElevated
import com.velvet.tv.theme.VelvetFaint
import com.velvet.tv.theme.VelvetFg
import com.velvet.tv.theme.VelvetMuted
import com.velvet.tv.theme.VelvetPureBlack
import com.velvet.tv.theme.VelvetRed
import com.velvet.tv.theme.VelvetSurface
import com.velvet.tv.theme.VelvetWarmWhite
import com.velvet.tv.ui.components.VelvetIcons
import com.velvet.tv.ui.components.VelvetMediaCard
import com.velvet.tv.ui.components.VelvetPrimaryPill
import com.velvet.tv.ui.components.VelvetRemoteHintBar
import com.velvet.tv.ui.components.VelvetSecondaryPill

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

@OptIn(ExperimentalTvMaterial3Api::class)
@Composable
fun TvLeftRail(
    activeTab: TvNavTab,
    activeProfile: TvProfile? = null,
    onSelectTab: (TvNavTab) -> Unit,
    onExpandNav: () -> Unit,
    modifier: Modifier = Modifier,
) {
    Box(
        modifier = modifier
            .width(62.dp)
            .fillMaxHeight()
            .background(
                Brush.horizontalGradient(
                    colorStops = arrayOf(
                        0.0f to VelvetPureBlack.copy(alpha = 0.72f),
                        0.72f to VelvetPureBlack.copy(alpha = 0.25f),
                        1.0f to Color.Transparent,
                    ),
                ),
            ),
    ) {
        Column(
            modifier = Modifier
                .fillMaxHeight()
                .padding(vertical = 28.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.Center,
        ) {
            Spacer(Modifier.weight(1f))

            Column(
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                RailTabs.forEach { (tab, label, icon) ->
                    val isActive = tab == activeTab
                    val interaction = remember { MutableInteractionSource() }
                    val focused by interaction.collectIsFocusedAsState()
                    Column(
                        horizontalAlignment = Alignment.CenterHorizontally,
                        modifier = Modifier
                            .clip(RoundedCornerShape(8.dp))
                            .onPreviewKeyEvent { event ->
                                val native = event.nativeKeyEvent
                                if (native.action == KeyEvent.ACTION_DOWN && native.keyCode == KeyEvent.KEYCODE_DPAD_RIGHT) {
                                    onExpandNav()
                                    true
                                } else {
                                    false
                                }
                            }
                            .onFocusChanged { state ->
                                if (state.isFocused) {
                                    // Keep rail crisp; user can press OK to jump or Right to expand
                                }
                            }
                            .background(if (focused) Color(0x26FFFFFF) else Color.Transparent)
                            .focusable(interactionSource = interaction)
                            .clickable(interactionSource = interaction, indication = null) { onSelectTab(tab) }
                            .padding(horizontal = 10.dp, vertical = 6.dp),
                    ) {
                        Image(
                            imageVector = icon,
                            contentDescription = label,
                            modifier = Modifier.size(20.dp),
                            colorFilter = ColorFilter.tint(
                                if (isActive || focused) VelvetFg else VelvetFg.copy(alpha = 0.56f),
                            ),
                        )
                        Spacer(Modifier.height(4.dp))
                        Box(
                            modifier = Modifier
                                .width(16.dp)
                                .height(2.dp)
                                .clip(RoundedCornerShape(PillRadius))
                                .background(if (isActive) VelvetRed else Color.Transparent),
                        )
                    }
                }
            }

            Spacer(Modifier.weight(1f))

            // Profile avatar at bottom of rail
            val avatarInteraction = remember { MutableInteractionSource() }
            val avatarFocused by avatarInteraction.collectIsFocusedAsState()
            Box(
                modifier = Modifier
                    .size(28.dp)
                    .clip(RoundedCornerShape(6.dp))
                    .background(Color(activeProfile?.avatarBgHex ?: 0xFFE50914L))
                    .then(
                        if (avatarFocused) Modifier.border(1.5.dp, VelvetFg, RoundedCornerShape(6.dp))
                        else Modifier
                    )
                    .focusable(interactionSource = avatarInteraction)
                    .clickable(interactionSource = avatarInteraction, indication = null, onClick = onExpandNav),
                contentAlignment = Alignment.Center,
            ) {
                Text(
                    text = activeProfile?.name?.take(1)?.uppercase() ?: "V",
                    color = VelvetFg,
                    fontSize = 13.sp,
                    fontWeight = FontWeight.Bold,
                )
            }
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
) {
    val activeItemRequester = remember { FocusRequester() }

    LaunchedEffect(visible) {
        if (visible) {
            runCatching { activeItemRequester.requestFocus() }
        }
    }

    AnimatedVisibility(
        visible = visible,
        enter = fadeIn(tween(180, easing = VelvetEaseOut)) +
            slideInHorizontally(tween(220, easing = VelvetEaseOut)) { -it / 3 },
        exit = fadeOut(tween(140)) +
            slideOutHorizontally(tween(160)) { -it / 3 },
        modifier = modifier.fillMaxSize(),
    ) {
        Box(
            modifier = Modifier
                .fillMaxSize()
                .background(
                    Brush.horizontalGradient(
                        colorStops = arrayOf(
                            0.0f to Color(0xFF000000),
                            0.24f to Color(0xFC000000),
                            0.36f to Color(0xF0000000),
                            0.52f to Color(0xA8000000),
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
            Column(
                modifier = Modifier
                    .width(284.dp)
                    .fillMaxHeight()
                    .background(Color(0xF5000000))
                    .padding(horizontal = 24.dp, vertical = 22.dp)
                    .clickable(
                        interactionSource = remember { MutableInteractionSource() },
                        indication = null,
                        onClick = {},
                    ),
            ) {
                // Profile switcher header
                val profInteraction = remember { MutableInteractionSource() }
                val profFocused by profInteraction.collectIsFocusedAsState()
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(10.dp))
                        .background(if (profFocused) Color(0x24FFFFFF) else Color(0x10FFFFFF))
                        .then(if (profFocused) Modifier.border(1.dp, VelvetFg.copy(alpha = 0.7f), RoundedCornerShape(10.dp)) else Modifier)
                        .focusable(interactionSource = profInteraction)
                        .clickable(interactionSource = profInteraction, indication = null) {
                            onDismiss()
                            onOpenProfiles()
                        }
                        .padding(horizontal = 12.dp, vertical = 10.dp),
                ) {
                    Box(
                        modifier = Modifier
                            .size(34.dp)
                            .clip(RoundedCornerShape(7.dp))
                            .background(Color(activeProfile?.avatarBgHex ?: 0xFFE50914L)),
                        contentAlignment = Alignment.Center,
                    ) {
                        Text(
                            text = activeProfile?.name?.take(1)?.uppercase() ?: "V",
                            color = VelvetFg,
                            fontSize = 15.sp,
                            fontWeight = FontWeight.Bold,
                        )
                    }
                    Column {
                        Text(
                            text = activeProfile?.name ?: "Profile 1",
                            color = VelvetFg,
                            fontSize = 14.sp,
                            fontWeight = FontWeight.SemiBold,
                            maxLines = 1,
                        )
                        Text(
                            text = "Who's watching?",
                            color = VelvetMuted,
                            fontSize = 11.sp,
                            maxLines = 1,
                        )
                    }
                }

                Spacer(Modifier.height(18.dp))

                Column(
                    verticalArrangement = Arrangement.spacedBy(4.dp),
                    modifier = Modifier.weight(1f),
                ) {
                    RailTabs.filter { it.first != TvNavTab.Settings }.forEach { (tab, label, icon) ->
                        SidebarNavItem(
                            label = label,
                            icon = icon,
                            isActive = tab == activeTab,
                            modifier = if (tab == activeTab) Modifier.focusRequester(activeItemRequester) else Modifier,
                            onClick = {
                                onDismiss()
                                onSelectTab(tab)
                            },
                        )
                    }
                }

                SidebarNavItem(
                    label = "Settings",
                    icon = VelvetIcons.Settings,
                    isActive = activeTab == TvNavTab.Settings,
                    onClick = {
                        onDismiss()
                        onSelectTab(TvNavTab.Settings)
                    },
                )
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
            .clip(RoundedCornerShape(8.dp))
            .background(
                when {
                    focused -> Color(0x28FFFFFF)
                    isActive -> Color(0x14FFFFFF)
                    else -> Color.Transparent
                },
            )
            .focusable(interactionSource = interaction)
            .clickable(interactionSource = interaction, indication = null, onClick = onClick)
            .padding(horizontal = 12.dp, vertical = 10.dp),
    ) {
        Box(
            modifier = Modifier
                .width(3.dp)
                .height(18.dp)
                .clip(RoundedCornerShape(PillRadius))
                .background(if (isActive) VelvetRed else Color.Transparent),
        )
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
        isLoading = true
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
            .background(VelvetPureBlack),
    ) {
        when {
            isLoading -> {
                Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                    Column(horizontalAlignment = Alignment.CenterHorizontally) {
                        VelvetBrandWordmark()
                        Spacer(Modifier.height(12.dp))
                        Text("Loading...", color = VelvetMuted, fontSize = 14.sp)
                    }
                }
            }

            errorMessage != null -> {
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
                    contentPadding = PaddingValues(bottom = 56.dp),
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

        TvLeftRail(
            activeTab = activeTab,
            activeProfile = activeProfile,
            onSelectTab = onSelectTab,
            onExpandNav = onExpandNav,
            modifier = Modifier.align(Alignment.CenterStart),
        )

        Box(
            modifier = Modifier
                .align(Alignment.BottomEnd)
                .padding(end = 34.dp, bottom = 8.dp),
        ) {
            VelvetRemoteHintBar(
                hints = VelvetRemoteHintDefaults,
                modifier = Modifier.width(340.dp),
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
    heroHeightDp: Int = 468,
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
                            0.0f to VelvetPureBlack.copy(alpha = 0.94f),
                            0.36f to VelvetPureBlack.copy(alpha = 0.62f),
                            0.68f to VelvetPureBlack.copy(alpha = 0.14f),
                            1.0f to Color.Transparent,
                        ),
                    ),
                ),
        )

        // Bottom-to-top scrim fading cleanly to pure black
        Box(
            modifier = Modifier
                .fillMaxSize()
                .background(
                    Brush.verticalGradient(
                        colorStops = arrayOf(
                            0.0f to VelvetPureBlack.copy(alpha = 0.25f),
                            0.45f to Color.Transparent,
                            0.84f to VelvetPureBlack.copy(alpha = 0.88f),
                            1.0f to VelvetPureBlack,
                        ),
                    ),
                ),
        )

        // Lowered hero metadata block matching tv-home.png
        Column(
            modifier = Modifier
                .fillMaxSize()
                .padding(start = 82.dp, end = 48.dp, top = topContentPaddingDp.dp, bottom = 36.dp),
            verticalArrangement = Arrangement.Bottom,
        ) {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Text(
                    text = "V",
                    color = VelvetRed,
                    fontSize = 15.sp,
                    fontWeight = FontWeight.Black,
                )
                Text(
                    text = eyebrow,
                    color = VelvetWarmWhite.copy(alpha = 0.82f),
                    fontSize = 11.sp,
                    fontWeight = FontWeight.SemiBold,
                    letterSpacing = 2.6.sp,
                )
            }

            Spacer(Modifier.height(6.dp))

            Text(
                text = item.title,
                color = VelvetFg,
                fontSize = 40.sp,
                lineHeight = 44.sp,
                fontWeight = FontWeight.ExtraBold,
                letterSpacing = (-0.8).sp,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.fillMaxWidth(0.54f),
            )

            if (item.overview.isNotBlank()) {
                Spacer(Modifier.height(10.dp))
                Text(
                    text = item.overview,
                    color = VelvetWarmWhite.copy(alpha = 0.86f),
                    fontSize = 14.sp,
                    lineHeight = 20.sp,
                    maxLines = 3,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.fillMaxWidth(0.46f),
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
            modifier = Modifier.padding(start = 82.dp),
        )

        TvLazyRow(
            contentPadding = PaddingValues(start = 82.dp, end = 48.dp, top = 4.dp, bottom = 6.dp),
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
                        // Subtle top-left V badge
                        Text(
                            text = "V",
                            color = VelvetRed,
                            fontSize = 13.sp,
                            fontWeight = FontWeight.Black,
                            modifier = Modifier
                                .align(Alignment.TopStart)
                                .padding(horizontal = 8.dp, vertical = 6.dp),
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
        Box(
            modifier = Modifier
                .size(10.dp)
                .clip(CircleShape)
                .background(VelvetRed),
        )
        Text(
            text = "VELVET",
            color = VelvetFg,
            fontSize = 20.sp,
            fontWeight = FontWeight.ExtraBold,
            letterSpacing = 4.sp,
        )
    }
}
