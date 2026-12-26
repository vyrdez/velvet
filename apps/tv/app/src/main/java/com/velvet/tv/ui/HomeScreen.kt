package com.velvet.tv.ui

import android.view.KeyEvent
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.focusGroup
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
import androidx.compose.ui.focus.focusProperties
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
import androidx.tv.foundation.lazy.list.itemsIndexed
import androidx.tv.material3.ExperimentalTvMaterial3Api
import androidx.tv.material3.Text
import coil.compose.AsyncImage
import com.velvet.tv.data.CategoryFeed
import com.velvet.tv.data.TvAvatarCatalog
import com.velvet.tv.data.VelvetCoreBridge
import com.velvet.tv.model.HomeFeed
import com.velvet.tv.model.MediaItem
import com.velvet.tv.model.TvNavTab
import com.velvet.tv.model.TvProfile
import com.velvet.tv.theme.FocusCornerRadius
import com.velvet.tv.theme.TvSafeMarginX
import com.velvet.tv.theme.TvSafeMarginY
import com.velvet.tv.theme.VelvetActivePillFill
import com.velvet.tv.theme.VelvetEaseOut
import com.velvet.tv.theme.VelvetFg
import com.velvet.tv.theme.VelvetFocusFill
import com.velvet.tv.theme.VelvetFocusRing
import com.velvet.tv.theme.VelvetFocusRingSoft
import com.velvet.tv.theme.VelvetGlassSubtle
import com.velvet.tv.theme.VelvetMuted
import com.velvet.tv.theme.VelvetPureBlack
import com.velvet.tv.theme.VelvetRed
import com.velvet.tv.theme.VelvetSecondaryText
import com.velvet.tv.theme.VelvetStar
import com.velvet.tv.theme.VelvetSurface
import com.velvet.tv.theme.VelvetWarmWhite
import com.velvet.tv.ui.components.VelvetGlidingFocusBox
import com.velvet.tv.ui.components.VelvetIcons
import com.velvet.tv.ui.components.VelvetMediaCard
import com.velvet.tv.ui.components.VelvetPrimaryPill
import com.velvet.tv.ui.components.VelvetSecondaryPill
import com.velvet.tv.ui.components.VelvetSkeletonHero
import com.velvet.tv.ui.components.VelvetSkeletonRow
import com.velvet.tv.ui.components.VelvetSlidingRailIndicator
import com.velvet.tv.ui.components.truncateAtWordBoundary
import com.velvet.tv.ui.components.velvetGlassBackground
import kotlinx.coroutines.CancellationException
import java.util.Locale

internal val VelvetContentStart = TvSafeMarginX // 24.dp overscan-safe X margin at 960x540dp

/**
 * In-memory feed cache shared across browse tabs so switching tabs renders cached content
 * immediately without flashing full-screen loading walls.
 */
internal object TvBrowseFeedCache {
    @Volatile var homeFeed: HomeFeed? = null
    @Volatile var moviesFeed: CategoryFeed? = null
    val discoverByKey: MutableMap<String, List<Pair<String, List<MediaItem>>>> = mutableMapOf()
    val animeByKey: MutableMap<String, Pair<List<MediaItem>, List<MediaItem>>> = mutableMapOf()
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
    val avatarRequester = remember { FocusRequester() }
    val railTabRequesters = remember(visibleTabs.size) { List(visibleTabs.size) { FocusRequester() } }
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
                        0.0f to VelvetPureBlack.copy(alpha = 0.90f),
                        0.72f to VelvetPureBlack.copy(alpha = 0.54f),
                        1.0f to Color.Transparent,
                    ),
                ),
            ),
    ) {
        // Real PC Studio profile avatar anchored at EXACT top-left (17.dp, 20.dp) matching ExpandedNavSidebar
        val avatarInteraction = remember { MutableInteractionSource() }
        val avatarFocused by avatarInteraction.collectIsFocusedAsState()
        val avatarShape = RoundedCornerShape(FocusCornerRadius)
        Box(
            modifier = Modifier
                .align(Alignment.TopStart)
                .padding(start = RailAvatarStartX, top = RailAvatarTopY)
                .size(RailAvatarSize)
                .focusRequester(avatarRequester)
                .focusProperties {
                    if (railTabRequesters.isNotEmpty()) {
                        down = railTabRequesters.first()
                    }
                    up = avatarRequester
                }
                .clip(avatarShape)
                .then(
                    if (avatarFocused) {
                        Modifier.border(1.75.dp, VelvetFocusRing, avatarShape)
                    } else {
                        Modifier
                    },
                )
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
                .tvActivateOnOk(onExpandNav)
                .clickable(interactionSource = avatarInteraction, indication = null, onClick = onExpandNav),
        ) {
            ProfileAvatarThumb(
                activeProfile = activeProfile,
                sizeDp = 34,
                cornerDp = 9,
            )
        }

        // Gliding 9.dp rounded white highlight across collapsed rail icons (zero red strip/underline!)
        Column(
            modifier = Modifier
                .fillMaxSize()
                .padding(top = RailAvatarTopY + RailAvatarSize + 18.dp, bottom = TvSafeMarginY),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            Box(
                modifier = Modifier
                    .width(44.dp)
                    .focusGroup(),
            ) {
                VelvetSlidingRailIndicator(
                    targetOffsetY = targetOffsetY,
                    itemHeight = RailItemHeight,
                    isExpanded = false,
                    cornerRadius = FocusCornerRadius,
                    color = if (focusedIdx in visibleTabs.indices) VelvetFocusFill else VelvetActivePillFill,
                    borderColor = if (focusedIdx in visibleTabs.indices) VelvetFocusRing else VelvetFocusRingSoft.copy(alpha = 0.45f),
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
                                .focusRequester(railTabRequesters[idx])
                                .focusProperties {
                                    up = if (idx == 0) avatarRequester else railTabRequesters[idx - 1]
                                    down = if (idx == visibleTabs.lastIndex) railTabRequesters[idx] else railTabRequesters[idx + 1]
                                }
                                .clip(RoundedCornerShape(FocusCornerRadius))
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
                                .tvActivateOnOk { onSelectTab(tab) }
                                .clickable(interactionSource = interaction, indication = null) {
                                    onSelectTab(tab)
                                },
                        ) {
                            Image(
                                imageVector = icon,
                                contentDescription = label,
                                modifier = Modifier.size(19.dp),
                                colorFilter = ColorFilter.tint(
                                    if (isActive || focused) VelvetFg else VelvetFg.copy(alpha = 0.56f),
                                ),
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
    val profileRequester = remember { FocusRequester() }
    val tabRequesters = remember(mainTabs.size) { List(mainTabs.size) { FocusRequester() } }
    val settingsRequester = remember { FocusRequester() }
    val internalRequester = remember { FocusRequester() }
    val activeItemRequester = initialFocusRequester ?: internalRequester

    LaunchedEffect(visible) {
        if (visible) {
            withFrameNanos { }
            withFrameNanos { }
            runCatching { activeItemRequester.requestFocus() }
        }
    }

    // Pure fade transition keeps ProfileAvatarThumb locked to the EXACT same (17.dp, 20.dp) coordinate
    // with zero teleporting or lateral jump when expanding/collapsing.
    AnimatedVisibility(
        visible = visible,
        enter = fadeIn(tween(170, easing = VelvetEaseOut)),
        exit = fadeOut(tween(120)),
        modifier = modifier.fillMaxSize(),
    ) {
        Box(
            modifier = Modifier
                .fillMaxSize()
                .background(
                    Brush.horizontalGradient(
                        colorStops = arrayOf(
                            0.0f to Color(0xD4000000),
                            0.27f to Color(0xA8000000),
                            0.52f to Color(0x3D000000),
                            1.0f to Color.Transparent,
                        ),
                    ),
                )
                .onPreviewKeyEvent { event ->
                    val native = event.nativeKeyEvent
                    if (native.action == KeyEvent.ACTION_DOWN &&
                        (
                            native.keyCode == KeyEvent.KEYCODE_DPAD_RIGHT ||
                                native.keyCode == KeyEvent.KEYCODE_BACK ||
                                native.keyCode == KeyEvent.KEYCODE_DEL ||
                                native.keyCode == KeyEvent.KEYCODE_ESCAPE
                            )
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
                    .width(240.dp)
                    .fillMaxHeight()
                    .clickable(
                        interactionSource = remember { MutableInteractionSource() },
                        indication = null,
                        onClick = {},
                    ),
            ) {
                // Separate blurred translucent glass backing layer so typography stays razor sharp (not an opaque slab)
                Box(
                    modifier = Modifier
                        .matchParentSize()
                        .velvetGlassBackground(cornerRadius = 0.dp, alpha = 0.14f, blurDp = 24.dp)
                        .background(
                            Brush.horizontalGradient(
                                colorStops = arrayOf(
                                    0.0f to Color(0xB808080B),
                                    0.84f to Color(0x8A08080B),
                                    1.0f to Color(0x2E08080B),
                                ),
                            ),
                        ),
                )

                // Single gliding 9.dp rounded white focus highlight spanning Profile + Main Tabs + Settings
                VelvetGlidingFocusBox(
                    cornerRadius = FocusCornerRadius,
                    fillColor = VelvetFocusFill,
                    borderColor = VelvetFocusRing,
                    borderWidth = 1.5.dp,
                    modifier = Modifier
                        .fillMaxSize()
                        .padding(
                            start = SidebarProfileRowStartX,
                            end = 14.dp,
                            top = SidebarProfileRowTopY,
                            bottom = TvSafeMarginY,
                        )
                        .focusGroup(),
                ) {
                    Column(modifier = Modifier.fillMaxSize()) {
                        // Profile switcher row: avatar starts at (9 + 8 = 17.dp, 14 + 6 = 20.dp) -> ZERO teleport!
                        val profInteraction = remember { MutableInteractionSource() }
                        val profFocused by profInteraction.collectIsFocusedAsState()
                        val openProfilesAction = {
                            onDismiss()
                            onOpenProfiles()
                        }
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(11.dp),
                            modifier = Modifier
                                .fillMaxWidth()
                                .focusRequester(profileRequester)
                                .focusProperties {
                                    up = profileRequester
                                    down = if (tabRequesters.isNotEmpty()) tabRequesters.first() else settingsRequester
                                }
                                .glidingFocusTarget(key = "sidebar_profile")
                                .clip(RoundedCornerShape(FocusCornerRadius))
                                .background(if (profFocused) Color.Transparent else VelvetGlassSubtle)
                                .tvActivateOnOk(openProfilesAction)
                                .clickable(
                                    interactionSource = profInteraction,
                                    indication = null,
                                    onClick = openProfilesAction,
                                )
                                .padding(horizontal = 8.dp, vertical = 6.dp),
                        ) {
                            ProfileAvatarThumb(
                                activeProfile = activeProfile,
                                sizeDp = 34,
                                cornerDp = 9,
                            )
                            Column(modifier = Modifier.weight(1f)) {
                                Text(
                                    text = activeProfile?.name ?: "Profile 1",
                                    color = VelvetFg,
                                    fontSize = 13.sp,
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

                        Spacer(Modifier.height(12.dp))

                        Column(
                            verticalArrangement = Arrangement.spacedBy(SidebarItemSpacing),
                            modifier = Modifier
                                .weight(1f)
                                .fillMaxWidth(),
                        ) {
                            mainTabs.forEachIndexed { idx, (tab, label, icon) ->
                                val isActive = tab == activeTab
                                val isAttachRequester = isActive ||
                                    (activeMainIdx == -1 && activeTab != TvNavTab.Settings && idx == 0)
                                val interaction = remember { MutableInteractionSource() }
                                val focused by interaction.collectIsFocusedAsState()
                                val selectAction = {
                                    onDismiss()
                                    onSelectTab(tab)
                                }
                                Row(
                                    verticalAlignment = Alignment.CenterVertically,
                                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                                    modifier = Modifier
                                        .fillMaxWidth()
                                        .height(SidebarItemHeight)
                                        .focusRequester(tabRequesters[idx])
                                        .then(
                                            if (isAttachRequester) Modifier.focusRequester(activeItemRequester)
                                            else Modifier,
                                        )
                                        .focusProperties {
                                            up = if (idx == 0) profileRequester else tabRequesters[idx - 1]
                                            down = if (idx == mainTabs.lastIndex) settingsRequester else tabRequesters[idx + 1]
                                        }
                                        .glidingFocusTarget(key = tab)
                                        .clip(RoundedCornerShape(FocusCornerRadius))
                                        .background(if (isActive && !focused) VelvetActivePillFill else Color.Transparent)
                                        .tvActivateOnOk(selectAction)
                                        .clickable(
                                            interactionSource = interaction,
                                            indication = null,
                                            onClick = selectAction,
                                        )
                                        .padding(horizontal = 12.dp),
                                ) {
                                    Image(
                                        imageVector = icon,
                                        contentDescription = null,
                                        modifier = Modifier.size(19.dp),
                                        colorFilter = ColorFilter.tint(if (isActive || focused) VelvetFg else VelvetMuted),
                                    )
                                    Text(
                                        text = label,
                                        color = if (isActive || focused) VelvetFg else VelvetMuted,
                                        fontSize = 14.sp,
                                        fontWeight = if (isActive || focused) FontWeight.SemiBold else FontWeight.Normal,
                                        maxLines = 1,
                                        overflow = TextOverflow.Ellipsis,
                                    )
                                }
                            }
                        }

                        // Settings anchored cleanly at bottom of sidebar
                        val settingsActive = activeTab == TvNavTab.Settings
                        val settingsInteraction = remember { MutableInteractionSource() }
                        val settingsFocused by settingsInteraction.collectIsFocusedAsState()
                        val openSettingsAction = {
                            onDismiss()
                            onSelectTab(TvNavTab.Settings)
                        }
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(12.dp),
                            modifier = Modifier
                                .fillMaxWidth()
                                .height(SidebarItemHeight)
                                .focusRequester(settingsRequester)
                                .then(
                                    if (settingsActive) Modifier.focusRequester(activeItemRequester)
                                    else Modifier,
                                )
                                .focusProperties {
                                    up = if (tabRequesters.isNotEmpty()) tabRequesters.last() else profileRequester
                                    down = settingsRequester
                                }
                                .glidingFocusTarget(key = TvNavTab.Settings)
                                .clip(RoundedCornerShape(FocusCornerRadius))
                                .background(if (settingsActive && !settingsFocused) VelvetActivePillFill else Color.Transparent)
                                .tvActivateOnOk(openSettingsAction)
                                .clickable(
                                    interactionSource = settingsInteraction,
                                    indication = null,
                                    onClick = openSettingsAction,
                                )
                                .padding(horizontal = 12.dp),
                        ) {
                            Image(
                                imageVector = VelvetIcons.Settings,
                                contentDescription = null,
                                modifier = Modifier.size(19.dp),
                                colorFilter = ColorFilter.tint(if (settingsActive || settingsFocused) VelvetFg else VelvetMuted),
                            )
                            Text(
                                text = "Settings",
                                color = if (settingsActive || settingsFocused) VelvetFg else VelvetMuted,
                                fontSize = 14.sp,
                                fontWeight = if (settingsActive || settingsFocused) FontWeight.SemiBold else FontWeight.Normal,
                                maxLines = 1,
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
    var feed by remember { mutableStateOf(TvBrowseFeedCache.homeFeed) }
    var errorMessage by remember { mutableStateOf<String?>(null) }
    var isLoading by remember { mutableStateOf(TvBrowseFeedCache.homeFeed == null) }
    val heroPlayRequester = remember { FocusRequester() }

    LaunchedEffect(activeTab) {
        if (feed == null) isLoading = true
        errorMessage = null
        try {
            val loaded = bridge.getHomeFeed()
            TvBrowseFeedCache.homeFeed = loaded
            feed = loaded
        } catch (ce: CancellationException) {
            throw ce
        } catch (err: Exception) {
            if (feed == null) {
                errorMessage = err.message ?: "Failed to load Velvet feed"
            }
        }
        isLoading = false
    }

    LaunchedEffect(feed != null, activeTab) {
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
                    verticalArrangement = Arrangement.spacedBy(18.dp),
                ) {
                    VelvetSkeletonHero(height = 316.dp)
                    VelvetSkeletonRow(
                        cardWidth = TvRowCardWidth,
                        cardHeight = TvRowCardHeight,
                        count = 4,
                    )
                }
            }

            errorMessage != null && feed == null -> {
                Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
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
                        VelvetPrimaryPill(label = "Open Search", icon = VelvetIcons.Search, onClick = onOpenSearch)
                    }
                }
            }

            feed != null -> {
                val homeFeed = feed!!
                val activeHero = remember(homeFeed, activeTab) {
                    when (activeTab) {
                        TvNavTab.TvShows -> homeFeed.trendingTv.firstOrNull() ?: homeFeed.hero
                        TvNavTab.NewPopular -> homeFeed.nowPlaying.firstOrNull() ?: homeFeed.trendingAll.firstOrNull() ?: homeFeed.hero
                        else -> homeFeed.hero ?: homeFeed.trendingAll.firstOrNull()
                    }
                }

                val rails: List<Triple<String, List<MediaItem>, Boolean>> = remember(homeFeed, activeTab, continueWatching, activeHero) {
                    val raw = buildList {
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
                    }
                    // Deduplicate hero item from row #1 (and first non-Continue-Watching row) so hero is NEVER repeated as card #1
                    var dedupedFirstContent = false
                    raw.mapIndexedNotNull { idx, (title, items, isCW) ->
                        val cleaned = if (!isCW && !dedupedFirstContent) {
                            dedupedFirstContent = true
                            deduplicateHeroItem(items, activeHero)
                        } else if (idx == 0) {
                            deduplicateHeroItem(items, activeHero)
                        } else {
                            items
                        }
                        if (cleaned.isNotEmpty()) Triple(title, cleaned, isCW) else null
                    }
                }

                // Hero lives strictly as item 0 inside TvLazyColumn so scrolling down cleanly removes Play/More Info
                TvLazyColumn(
                    modifier = Modifier.fillMaxSize(),
                    contentPadding = PaddingValues(bottom = 36.dp),
                    verticalArrangement = Arrangement.spacedBy(18.dp),
                ) {
                    if (activeHero != null) {
                        item(key = "hero_spotlight_${activeTab.name}") {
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

                    itemsIndexed(rails, key = { _, triple -> "${activeTab.name}_${triple.first}" }) { _, (title, items, isCW) ->
                        MediaPosterRail(
                            title = title,
                            items = items,
                            isContinueWatching = isCW,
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
    heroHeightDp: Int = 316,
    topContentPaddingDp: Int = 0,
    extraMetaLabel: String? = null,
    upFocusRequester: FocusRequester? = null,
) {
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
                            0.40f to VelvetPureBlack.copy(alpha = 0.62f),
                            0.72f to VelvetPureBlack.copy(alpha = 0.14f),
                            1.0f to Color.Transparent,
                        ),
                    ),
                ),
        )

        // Top & bottom feathered scrim fading cleanly into #000000
        Box(
            modifier = Modifier
                .fillMaxSize()
                .background(
                    Brush.verticalGradient(
                        colorStops = arrayOf(
                            0.0f to VelvetPureBlack.copy(alpha = 0.56f),
                            0.28f to Color.Transparent,
                            0.74f to VelvetPureBlack.copy(alpha = 0.80f),
                            1.0f to VelvetPureBlack,
                        ),
                    ),
                ),
        )

        // Bounded hero metadata block (<= 52% width at 960x540dp)
        Column(
            modifier = Modifier
                .fillMaxSize()
                .padding(
                    start = VelvetContentStart,
                    end = TvSafeMarginX,
                    top = (TvSafeMarginY + topContentPaddingDp.dp),
                    bottom = if (heroHeightDp < 290) 14.dp else 20.dp,
                ),
            verticalArrangement = Arrangement.Bottom,
        ) {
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

            Spacer(Modifier.height(4.dp))

            Text(
                text = item.title,
                color = VelvetFg,
                fontSize = 30.sp,
                lineHeight = 34.sp,
                fontWeight = FontWeight.ExtraBold,
                letterSpacing = (-0.6).sp,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.fillMaxWidth(0.54f),
            )

            // Compact metadata line: Year · ★ Rating · Format/Runtime · Genres
            Spacer(Modifier.height(6.dp))
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(6.dp),
                modifier = Modifier.fillMaxWidth(0.56f),
            ) {
                var needsDot = false
                if (!yearLabel.isNullOrBlank()) {
                    Text(
                        text = yearLabel,
                        color = VelvetSecondaryText,
                        fontSize = 12.sp,
                        fontWeight = FontWeight.Medium,
                        maxLines = 1,
                    )
                    needsDot = true
                }
                if (ratingLabel != null) {
                    if (needsDot) MetadataDot()
                    Text(
                        text = "★ $ratingLabel",
                        color = VelvetStar,
                        fontSize = 12.sp,
                        fontWeight = FontWeight.SemiBold,
                        maxLines = 1,
                    )
                    needsDot = true
                }
                if (typeLabel.isNotBlank()) {
                    if (needsDot) MetadataDot()
                    Text(
                        text = typeLabel,
                        color = VelvetSecondaryText,
                        fontSize = 12.sp,
                        fontWeight = FontWeight.Medium,
                        maxLines = 1,
                    )
                    needsDot = true
                }
                if (genresLabel.isNotBlank()) {
                    if (needsDot) MetadataDot()
                    Text(
                        text = genresLabel,
                        color = VelvetMuted,
                        fontSize = 12.sp,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            }

            if (boundedOverview.isNotBlank()) {
                Spacer(Modifier.height(7.dp))
                Text(
                    text = boundedOverview,
                    color = VelvetWarmWhite.copy(alpha = 0.84f),
                    fontSize = 12.5.sp,
                    lineHeight = 17.5.sp,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.fillMaxWidth(0.52f),
                )
            }

            Spacer(Modifier.height(14.dp))

            Row(
                horizontalArrangement = Arrangement.spacedBy(10.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                VelvetPrimaryPill(
                    label = "Play",
                    icon = VelvetIcons.Play,
                    onClick = onPlay,
                    modifier = Modifier
                        .focusRequester(playFocusRequester)
                        .then(
                            if (upFocusRequester != null) {
                                Modifier.focusProperties { up = upFocusRequester }
                            } else {
                                Modifier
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
                    label = "More Info",
                    icon = VelvetIcons.Info,
                    onClick = onMoreInfo,
                    modifier = if (upFocusRequester != null) {
                        Modifier.focusProperties { up = upFocusRequester }
                    } else {
                        Modifier
                    },
                )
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
    onItemFocused: (MediaItem) -> Unit = {},
    onItemClick: (MediaItem) -> Unit,
    onItemLongClick: (MediaItem) -> Unit = {},
    onEdgeLeft: () -> Unit = {},
) {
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
            modifier = Modifier.padding(start = VelvetContentStart, end = TvSafeMarginX),
        )

        Box(modifier = Modifier.fillMaxWidth()) {
            TvLazyRow(
                contentPadding = PaddingValues(start = VelvetContentStart, end = 64.dp, top = 6.dp, bottom = 8.dp),
                horizontalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                itemsIndexed(items, key = { idx, item -> "${title}_${item.mediaType}_${item.id}_$idx" }) { index, item ->
                    val isFirst = index == 0
                    val cardTitle = remember(item.title) { truncateAtWordBoundary(item.title, 28) }
                    VelvetMediaCard(
                        imageUrl = item.backdropUrl ?: item.posterUrl,
                        title = item.title,
                        width = TvRowCardWidth,
                        height = TvRowCardHeight,
                        showBottomScrim = true,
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
                            // Extra bottom contrast guard for bright thumbnails
                            Box(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .height(54.dp)
                                    .align(Alignment.BottomCenter)
                                    .background(
                                        Brush.verticalGradient(
                                            colorStops = arrayOf(
                                                0.0f to Color.Transparent,
                                                0.55f to Color(0x7A000000),
                                                1.0f to Color(0xE8000000),
                                            ),
                                        ),
                                    ),
                            )
                            Text(
                                text = cardTitle,
                                color = VelvetFg,
                                fontSize = 11.5.sp,
                                fontWeight = FontWeight.Medium,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                                modifier = Modifier
                                    .align(Alignment.BottomStart)
                                    .padding(horizontal = 9.dp, vertical = if (isContinueWatching) 10.dp else 7.dp),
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

            // Clean right-edge horizontal fade gradient so partially visible cards never clip harshly mid-character
            Box(
                modifier = Modifier
                    .align(Alignment.CenterEnd)
                    .width(56.dp)
                    .height(TvRowCardHeight + 16.dp)
                    .background(
                        Brush.horizontalGradient(
                            colorStops = arrayOf(
                                0.0f to Color.Transparent,
                                0.65f to VelvetPureBlack.copy(alpha = 0.78f),
                                1.0f to VelvetPureBlack,
                            ),
                        ),
                    ),
            )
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
