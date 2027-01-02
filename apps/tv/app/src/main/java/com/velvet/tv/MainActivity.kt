package com.velvet.tv

import android.os.Bundle
import android.view.KeyEvent
import androidx.activity.ComponentActivity
import androidx.activity.compose.BackHandler
import androidx.activity.compose.setContent
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.foundation.background
import androidx.compose.foundation.focusGroup
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusDirection
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.focusRestorer
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.unit.dp
import androidx.navigation.NavHostController
import androidx.navigation.NavType
import androidx.navigation.compose.NavHost
import androidx.navigation.compose.composable
import androidx.navigation.compose.currentBackStackEntryAsState
import androidx.navigation.compose.rememberNavController
import androidx.navigation.navArgument
import com.velvet.tv.data.TvPreferences
import com.velvet.tv.data.VelvetCoreBridge
import com.velvet.tv.model.ActiveStreamInfo
import com.velvet.tv.model.ContextMenuTarget
import com.velvet.tv.model.MediaItem
import com.velvet.tv.model.StreamSource
import com.velvet.tv.model.TvNavTab
import com.velvet.tv.model.TvSettings
import com.velvet.tv.theme.VelvetEaseOut
import com.velvet.tv.theme.VelvetPureBlack
import com.velvet.tv.theme.VelvetTvTheme
import com.velvet.tv.theme.surfaceCanvasColor
import com.velvet.tv.ui.components.LocalVelvetLogoLoader
import com.velvet.tv.ui.components.LocalVelvetModalFocusState
import com.velvet.tv.ui.components.LocalVelvetPrimaryFocusRegistry
import com.velvet.tv.ui.components.VelvetModalFocusState
import com.velvet.tv.ui.components.VelvetPrimaryFocusRegistry
import com.velvet.tv.ui.components.velvetBlockFocusWhen
import com.velvet.tv.ui.AnimeScreen
import com.velvet.tv.ui.ChooseAvatarScreen
import com.velvet.tv.ui.ContextMenuDialog
import com.velvet.tv.ui.DetailScreen
import com.velvet.tv.ui.DiscoverScreen
import com.velvet.tv.ui.EditProfileModal
import com.velvet.tv.ui.ExpandedNavSidebar
import com.velvet.tv.ui.HomeScreen
import com.velvet.tv.ui.LocalTvStrings
import com.velvet.tv.ui.MoviesScreen
import com.velvet.tv.ui.MyListScreen
import com.velvet.tv.ui.PlayerScreen
import com.velvet.tv.ui.ProfilePickerScreen
import com.velvet.tv.ui.RemoteNavMapDialog
import com.velvet.tv.ui.SearchScreen
import com.velvet.tv.ui.SettingsScreen
import com.velvet.tv.ui.SourceChooserScreen
import com.velvet.tv.ui.TvBrowseFeedCache
import com.velvet.tv.ui.TvLeftRail
import com.velvet.tv.ui.classifySourceTier
import com.velvet.tv.ui.tvStringsFor
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull

class MainActivity : ComponentActivity() {
    private lateinit var bridge: VelvetCoreBridge
    private lateinit var prefs: TvPreferences
    private val lifecycleScope = CoroutineScope(SupervisorJob() + Dispatchers.IO)

    @Volatile
    private var isTextInputFocused = false
    private var consumedBackKeyDown = false

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)

        bridge = VelvetCoreBridge(applicationContext)
        prefs = TvPreferences(applicationContext)

        lifecycleScope.launch {
            val seeded = runCatching { prefs.ensureBuiltinBackendsSeeded(bridge) }.getOrNull()
            val effective = seeded ?: prefs.getSettings()
            runCatching { bridge.applySettings(effective) }
            runCatching { bridge.applyCacheLimit(prefs.effectiveCacheLimitMb(effective)) }
        }

        val startRoute = TvRoutes.sanitizeStartRoute(intent?.getStringExtra(TvRoutes.EXTRA_START_ROUTE))

        setContent {
            VelvetTvTheme {
                Box(
                    modifier = Modifier
                        .fillMaxSize()
                        .background(VelvetPureBlack),
                ) {
                    VelvetTvApp(
                        bridge = bridge,
                        prefs = prefs,
                        startRoute = startRoute,
                        onTextInputFocusChanged = { focused -> isTextInputFocused = focused },
                    )
                }
            }
        }
    }

    override fun dispatchKeyEvent(event: KeyEvent): Boolean {
        val isBackAlias = event.keyCode == KeyEvent.KEYCODE_DEL || event.keyCode == KeyEvent.KEYCODE_ESCAPE
        if (isBackAlias) {
            if (event.action == KeyEvent.ACTION_DOWN) {
                if (!isTextInputFocused) {
                    consumedBackKeyDown = true
                    if (event.repeatCount == 0) {
                        onBackPressedDispatcher.onBackPressed()
                    }
                    return true
                }
            } else if (event.action == KeyEvent.ACTION_UP && consumedBackKeyDown) {
                consumedBackKeyDown = false
                return true
            }
        }
        return super.dispatchKeyEvent(event)
    }

    override fun onStop() {
        super.onStop()
        if (!isChangingConfigurations && ::prefs.isInitialized && ::bridge.isInitialized && prefs.getSettings().clearCacheOnExit) {
            lifecycleScope.launch {
                runCatching { bridge.clearStreamCache() }
            }
        }
    }

    override fun onDestroy() {
        if (::bridge.isInitialized) {
            runCatching { bridge.shutdown() }
        }
        lifecycleScope.cancel()
        super.onDestroy()
    }
}

private fun NavHostController.navigateSingleTop(route: String) {
    navigate(route) {
        launchSingleTop = true
        restoreState = true
        popUpTo(graph.startDestinationId) {
            saveState = true
        }
    }
}

private fun placeholderStreamSource(
    title: String,
    mediaId: Long,
    season: Int?,
    episode: Int?,
): StreamSource = StreamSource(
    id = "pending:$mediaId:${season ?: 0}:${episode ?: 0}",
    title = title,
    provider = "Resolving",
    quality = "Auto",
)

private fun emptyActiveStreamInfo(): ActiveStreamInfo = ActiveStreamInfo(
    infoHash = "",
    fileIdx = 0,
    fileName = "",
    fileSize = 0L,
    streamUrl = "",
    downloadedBytes = 0L,
    downloadSpeedMbps = 0.0,
    peersLive = 0,
    progressPct = 0.0,
    state = "resolving",
)

@OptIn(ExperimentalComposeUiApi::class)
@Composable
private fun VelvetTvApp(
    bridge: VelvetCoreBridge,
    prefs: TvPreferences,
    startRoute: String,
    onTextInputFocusChanged: (Boolean) -> Unit,
) {
    val navController = rememberNavController()
    val scope = rememberCoroutineScope()
    val backStackEntry by navController.currentBackStackEntryAsState()
    val currentRoute = backStackEntry?.destination?.route
    val effectiveRoute = currentRoute ?: startRoute
    val activeTab = TvRoutes.tabForRoute(effectiveRoute)
    val showLeftRail = TvRoutes.showsLeftRail(effectiveRoute)
    val isFullBleedHeroRoute = TvRoutes.isFullBleedHeroRoute(effectiveRoute)

    var state by remember { mutableStateOf(VelvetTvAppState.loadFrom(prefs)) }
    var searchInputFocused by remember { mutableStateOf(false) }
    var profileInputFocused by remember { mutableStateOf(false) }
    var settingsInputFocused by remember { mutableStateOf(false) }
    var wasSidebarExpanded by remember { mutableStateOf(false) }
    var wasModalOverlayOpen by remember { mutableStateOf(false) }
    var wasInPlayer by remember { mutableStateOf(false) }
    var pendingRouteTransitionDelay by remember { mutableStateOf(false) }
    var contentHasFocus by remember { mutableStateOf(false) }
    var contentFocusNonce by remember { mutableIntStateOf(0) }
    var feedRefreshKey by remember { mutableIntStateOf(0) }

    val focusManager = LocalFocusManager.current
    val modalFocusState = remember { VelvetModalFocusState() }
    val primaryFocusRegistry = remember { VelvetPrimaryFocusRegistry() }
    val sidebarFocusRequester = remember { FocusRequester() }
    val contentFocusRequester = remember { FocusRequester() }

    val sidebarOpen = showLeftRail && state.navExpanded
    val editSession = state.profileEdit
    val showingEditModal = editSession != null && effectiveRoute != TvRoutes.CHOOSE_AVATAR
    val menuTarget = state.contextMenuTarget
    val hasModalOverlay = menuTarget != null || showingEditModal || state.showRemoteNavMap
    val hasHostOverlay = sidebarOpen || hasModalOverlay
    val blockContentFocus = hasHostOverlay
    val currentBlockContentFocus by rememberUpdatedState(blockContentFocus)

    LaunchedEffect(Unit) {
        val seeded = runCatching { prefs.ensureBuiltinBackendsSeeded(bridge) }.getOrNull()
        if (seeded != null) {
            state = state.copy(settings = seeded)
            runCatching { bridge.applySettings(seeded) }
        }
    }

    // Never leave Backspace trapped in text-edit mode after navigating away or dismissing modal.
    // Also defer clearing activePlayback past popExitTransition so Player exit never flashes null/loading.
    LaunchedEffect(effectiveRoute) {
        if (effectiveRoute != TvRoutes.SEARCH) {
            searchInputFocused = false
        }
        if (effectiveRoute != TvRoutes.SETTINGS) {
            settingsInputFocused = false
        }
        if (!TvRoutes.showsLeftRail(effectiveRoute) && state.navExpanded) {
            state = state.copy(navExpanded = false)
        }
        if (effectiveRoute == TvRoutes.PLAYER) {
            wasInPlayer = true
        } else if (wasInPlayer && effectiveRoute != TvRoutes.SOURCE_CHOOSER) {
            wasInPlayer = false
            runCatching { bridge.cancelPreload() }
            // Allow popped destination (Detail Play or Home card) to reclaim focus cleanly.
            withFrameNanos { }
            withFrameNanos { }
            if (!contentHasFocus && !blockContentFocus) {
                if (!primaryFocusRegistry.requestPrimaryFocus()) {
                    runCatching { contentFocusRequester.requestFocus() }
                }
                withFrameNanos { }
                if (!contentHasFocus) {
                    focusManager.moveFocus(FocusDirection.Enter)
                }
            }
            delay(220L)
            val routeNow = navController.currentDestination?.route
            if (routeNow != TvRoutes.PLAYER && routeNow != TvRoutes.SOURCE_CHOOSER && state.activePlayback != null) {
                state = state.copy(activePlayback = null)
            }
        } else if (
            effectiveRoute == TvRoutes.SETTINGS ||
            effectiveRoute == TvRoutes.PROFILES ||
            effectiveRoute == TvRoutes.CHOOSE_AVATAR ||
            effectiveRoute == TvRoutes.MY_LIST
        ) {
            runCatching { bridge.cancelPreload() }
        }
    }

    LaunchedEffect(state.profileEdit) {
        if (state.profileEdit == null) {
            profileInputFocused = false
        }
    }

    LaunchedEffect(searchInputFocused, profileInputFocused, settingsInputFocused) {
        onTextInputFocusChanged(searchInputFocused || profileInputFocused || settingsInputFocused)
    }

    suspend fun restoreContentFocus() {
        if (pendingRouteTransitionDelay) {
            pendingRouteTransitionDelay = false
            // Wait past NavHost enterTransition (190ms) when switching tabs so new screen mounts.
            delay(220L)
        }
        val startNanos = withFrameNanos { it }
        var attempt = 0
        while (true) {
            val frameNanos = withFrameNanos { it }
            val elapsedMs = (frameNanos - startNanos) / 1_000_000L
            if (currentBlockContentFocus) return
            if (!contentHasFocus) {
                when (attempt % 3) {
                    0 -> primaryFocusRegistry.requestPrimaryFocus()
                    1 -> focusManager.moveFocus(FocusDirection.Enter)
                    2 -> runCatching { contentFocusRequester.requestFocus() }
                }
            }
            attempt++
            if (attempt >= 14 && elapsedMs >= 220L) return
        }
    }

    LaunchedEffect(contentFocusNonce) {
        if (contentFocusNonce > 0 && !blockContentFocus) {
            restoreContentFocus()
        }
    }

    // Deterministic repeatable open/close/reopen focus handoff for ExpandedNavSidebar.
    LaunchedEffect(sidebarOpen) {
        if (sidebarOpen) {
            wasSidebarExpanded = true
            repeat(4) {
                withFrameNanos { }
                if (runCatching { sidebarFocusRequester.requestFocus() }.isSuccess) {
                    return@LaunchedEffect
                }
            }
        } else if (wasSidebarExpanded) {
            wasSidebarExpanded = false
            if (!hasModalOverlay) {
                restoreContentFocus()
            }
        }
    }

    // Deterministic focus restore after dismissing ContextMenu, EditProfile, or RemoteNavMap.
    LaunchedEffect(hasModalOverlay) {
        if (hasModalOverlay) {
            wasModalOverlayOpen = true
        } else if (wasModalOverlayOpen) {
            wasModalOverlayOpen = false
            if (!sidebarOpen) {
                restoreContentFocus()
            }
        }
    }

    fun refreshFromPrefs() {
        state = VelvetTvAppState.loadFrom(prefs).copy(
            navExpanded = state.navExpanded,
            contextMenuTarget = state.contextMenuTarget,
            profileEdit = state.profileEdit,
            showRemoteNavMap = state.showRemoteNavMap,
            activePlayback = state.activePlayback,
            sourceChooser = state.sourceChooser,
        )
    }

    fun persistSettings(updated: TvSettings) {
        val prev = state.settings
        val saved = prefs.updateSettings(updated)
        val limitMb = prefs.effectiveCacheLimitMb(saved)
        val needsFeedRefresh = prev.appLanguage != saved.appLanguage ||
            prev.countryOverride != saved.countryOverride ||
            prev.countryAutoDetect != saved.countryAutoDetect ||
            prev.tmdbApiKey != saved.tmdbApiKey
        state = state.copy(settings = saved)
        scope.launch {
            withContext(Dispatchers.IO) {
                runCatching { bridge.applySettings(saved) }
                runCatching { bridge.applyCacheLimit(limitMb) }
            }
            if (needsFeedRefresh) {
                TvBrowseFeedCache.clear()
                feedRefreshKey++
            }
        }
    }

    fun expandSidebar() {
        if (showLeftRail && !state.navExpanded && !hasModalOverlay && !modalFocusState.hasActiveModal) {
            state = state.copy(navExpanded = true)
        }
    }

    fun collapseSidebar() {
        if (state.navExpanded) {
            state = state.copy(navExpanded = false)
        }
    }

    fun enterContentFromRail() {
        if (state.navExpanded) {
            collapseSidebar()
        } else if (!blockContentFocus) {
            contentFocusNonce++
        }
    }

    fun selectTab(tab: TvNavTab) {
        val target = TvRoutes.fromTab(tab)
        if (target != effectiveRoute) {
            pendingRouteTransitionDelay = true
        }
        state = state.copy(navExpanded = false)
        navController.navigateSingleTop(target)
    }

    fun openContextMenu(item: MediaItem, isContinueWatching: Boolean) {
        state = state.copy(
            contextMenuTarget = ContextMenuTarget(
                item = item,
                isContinueWatching = isContinueWatching,
            ),
        )
    }

    val rootBg = surfaceCanvasColor(state.settings.surfaceTheme)
    val tvStrings = remember(state.settings.appLanguage) { tvStringsFor(state.settings.appLanguage) }
    val logoLoader: suspend (String, Long) -> String? = remember(bridge, state.settings.appLanguage) {
        bridge::getMediaLogoUrl
    }

    VelvetTvTheme(
        surfaceTheme = state.settings.surfaceTheme,
        accentColorHex = state.settings.accentColorHex,
        uiScalePct = state.settings.uiScalePct,
        reduceMotionMode = state.settings.reduceMotionMode,
    ) {
        CompositionLocalProvider(
            LocalVelvetModalFocusState provides modalFocusState,
            LocalVelvetPrimaryFocusRegistry provides primaryFocusRegistry,
            LocalVelvetLogoLoader provides logoLoader,
            LocalTvStrings provides tvStrings,
        ) {
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .background(rootBg),
            ) {
                // Content pane sits cleanly to the right of the persistent collapsed rail on non-full-bleed routes.
                // Strict focus isolation blocks background focus whenever ANY host overlay is open.
                Box(
                    modifier = Modifier
                        .fillMaxSize()
                        .padding(
                            start = if (showLeftRail && !isFullBleedHeroRoute) {
                                TvRoutes.LEFT_RAIL_WIDTH_DP.dp
                            } else {
                                0.dp
                            },
                        )
                        .velvetBlockFocusWhen(blockContentFocus)
                        .focusRequester(contentFocusRequester)
                        .focusGroup(),
                ) {
            NavHost(
                navController = navController,
                startDestination = startRoute,
                enterTransition = {
                    fadeIn(tween(190, easing = VelvetEaseOut)) +
                        scaleIn(initialScale = 0.985f, animationSpec = tween(190, easing = VelvetEaseOut))
                },
                exitTransition = { fadeOut(tween(130)) },
                popEnterTransition = {
                    fadeIn(tween(190, easing = VelvetEaseOut)) +
                        scaleIn(initialScale = 0.985f, animationSpec = tween(190, easing = VelvetEaseOut))
                },
                popExitTransition = { fadeOut(tween(130)) },
                modifier = Modifier
                    .fillMaxSize()
                    .background(rootBg)
                    .onFocusChanged { contentHasFocus = it.hasFocus },
            ) {
                composable(TvRoutes.PROFILES) {
                    ProfilePickerScreen(
                        profiles = state.profiles,
                        activeProfileId = state.activeProfile.id,
                        maxProfiles = TvPreferences.MAX_PROFILES,
                        onSelectProfile = { profile ->
                            prefs.setActiveProfile(profile.id)
                            refreshFromPrefs()
                            navController.navigate(TvRoutes.HOME) {
                                popUpTo(TvRoutes.PROFILES) { inclusive = true }
                                launchSingleTop = true
                            }
                        },
                        onEditProfile = { profile ->
                            state = state.copy(
                                profileEdit = ProfileEditSession(
                                    initialProfile = profile,
                                    selectedAvatarRes = profile.avatarRes,
                                ),
                            )
                        },
                        onAddProfile = {
                            state = state.copy(profileEdit = ProfileEditSession())
                        },
                    )
                }

                composable(TvRoutes.HOME) {
                    key(feedRefreshKey) {
                        HomeScreen(
                            bridge = bridge,
                            activeTab = TvNavTab.Home,
                            continueWatching = state.continueWatching,
                            activeProfile = state.activeProfile,
                            onSelectTab = ::selectTab,
                            onExpandNav = ::expandSidebar,
                            onOpenDetail = { mediaType, id ->
                                navController.navigate(TvRoutes.detail(mediaType, id))
                            },
                            onContextMenu = ::openContextMenu,
                            sidebarOpen = sidebarOpen,
                            hasModalOverlay = hasModalOverlay,
                            showTop10Row = state.settings.showTop10Row,
                            showImdbBadge = state.settings.showImdbBadge,
                        )
                    }
                }

                composable(TvRoutes.DISCOVER) {
                    key(feedRefreshKey) {
                        DiscoverScreen(
                            bridge = bridge,
                            activeProfile = state.activeProfile,
                            onSelectTab = ::selectTab,
                            onExpandNav = ::expandSidebar,
                            onOpenDetail = { mediaType, id ->
                                navController.navigate(TvRoutes.detail(mediaType, id))
                            },
                            onContextMenu = ::openContextMenu,
                            sidebarOpen = sidebarOpen,
                            hasModalOverlay = hasModalOverlay,
                            showTop10Row = state.settings.showTop10Row,
                            showImdbBadge = state.settings.showImdbBadge,
                        )
                    }
                }

                composable(TvRoutes.NEW_POPULAR) {
                    key(feedRefreshKey) {
                        HomeScreen(
                            bridge = bridge,
                            activeTab = TvNavTab.NewPopular,
                            continueWatching = state.continueWatching,
                            activeProfile = state.activeProfile,
                            onSelectTab = ::selectTab,
                            onExpandNav = ::expandSidebar,
                            onOpenDetail = { mediaType, id ->
                                navController.navigate(TvRoutes.detail(mediaType, id))
                            },
                            onContextMenu = ::openContextMenu,
                            sidebarOpen = sidebarOpen,
                            hasModalOverlay = hasModalOverlay,
                            showTop10Row = state.settings.showTop10Row,
                            showImdbBadge = state.settings.showImdbBadge,
                        )
                    }
                }

                composable(TvRoutes.TV_SHOWS) {
                    key(feedRefreshKey) {
                        HomeScreen(
                            bridge = bridge,
                            activeTab = TvNavTab.TvShows,
                            continueWatching = state.continueWatching,
                            activeProfile = state.activeProfile,
                            onSelectTab = ::selectTab,
                            onExpandNav = ::expandSidebar,
                            onOpenDetail = { mediaType, id ->
                                navController.navigate(TvRoutes.detail(mediaType, id))
                            },
                            onContextMenu = ::openContextMenu,
                            sidebarOpen = sidebarOpen,
                            hasModalOverlay = hasModalOverlay,
                            showTop10Row = state.settings.showTop10Row,
                            showImdbBadge = state.settings.showImdbBadge,
                        )
                    }
                }

                composable(TvRoutes.MOVIES) {
                    key(feedRefreshKey) {
                        MoviesScreen(
                            bridge = bridge,
                            activeProfile = state.activeProfile,
                            onSelectTab = ::selectTab,
                            onExpandNav = ::expandSidebar,
                            onOpenDetail = { mediaType, id ->
                                navController.navigate(TvRoutes.detail(mediaType, id))
                            },
                            onContextMenu = ::openContextMenu,
                            sidebarOpen = sidebarOpen,
                            hasModalOverlay = hasModalOverlay,
                            showTop10Row = state.settings.showTop10Row,
                            showImdbBadge = state.settings.showImdbBadge,
                        )
                    }
                }

                composable(TvRoutes.ANIME) {
                    key(feedRefreshKey) {
                        AnimeScreen(
                            bridge = bridge,
                            activeProfile = state.activeProfile,
                            onSelectTab = ::selectTab,
                            onExpandNav = ::expandSidebar,
                            onOpenDetail = { mediaType, id ->
                                navController.navigate(TvRoutes.detail(mediaType, id))
                            },
                            onContextMenu = ::openContextMenu,
                            sidebarOpen = sidebarOpen,
                            hasModalOverlay = hasModalOverlay,
                            showTop10Row = state.settings.showTop10Row,
                            showImdbBadge = state.settings.showImdbBadge,
                        )
                    }
                }

                composable(TvRoutes.MY_LIST) {
                    MyListScreen(
                        items = state.myList,
                        activeProfile = state.activeProfile,
                        onSelectTab = ::selectTab,
                        onExpandNav = ::expandSidebar,
                        onOpenDetail = { mediaType, id ->
                            navController.navigate(TvRoutes.detail(mediaType, id))
                        },
                        onContextMenu = ::openContextMenu,
                    )
                }

                composable(TvRoutes.SEARCH) {
                    SearchScreen(
                        bridge = bridge,
                        activeProfile = state.activeProfile,
                        onSelectTab = ::selectTab,
                        onExpandNav = ::expandSidebar,
                        onBack = { navController.popBackStack() },
                        onOpenDetail = { mediaType, id ->
                            navController.navigate(TvRoutes.detail(mediaType, id))
                        },
                        onContextMenu = ::openContextMenu,
                        onTextInputFocusChanged = { focused -> searchInputFocused = focused },
                    )
                }

                composable(
                    route = TvRoutes.DETAIL,
                    arguments = listOf(
                        navArgument("mediaType") { type = NavType.StringType },
                        navArgument("id") { type = NavType.LongType },
                    ),
                ) { backStack ->
                    val mediaType = backStack.arguments?.getString("mediaType") ?: "movie"
                    val id = backStack.arguments?.getLong("id") ?: 0L
                    val continueEntry = prefs.getContinueWatching(state.activeProfile.id)
                        .firstOrNull { it.item.mediaType == mediaType && it.item.id == id }
                    val inMyList = prefs.isInMyList(mediaType, id, state.activeProfile.id)
                    val userReaction = prefs.getRating(mediaType, id, state.activeProfile.id)

                    DetailScreen(
                        bridge = bridge,
                        mediaType = mediaType,
                        mediaId = id,
                        inMyList = inMyList,
                        resumeSeason = continueEntry?.season,
                        resumeEpisode = continueEntry?.episode,
                        resumeProgressFraction = continueEntry?.progressFraction ?: 0f,
                        settings = state.settings,
                        userReaction = userReaction,
                        onSetReaction = { reaction ->
                            prefs.setRating(mediaType, id, reaction, state.activeProfile.id)
                            refreshFromPrefs()
                        },
                        onBack = { navController.popBackStack() },
                        onToggleMyList = { item ->
                            prefs.toggleMyList(item, state.activeProfile.id)
                            refreshFromPrefs()
                        },
                        onOpenSources = { title, sources, season, episode ->
                            state = state.copy(
                                sourceChooser = SourceChooserSession(
                                    title = title,
                                    subtitle = if (season != null && episode != null) "S$season:E$episode" else null,
                                    sources = sources,
                                    activeSourceId = state.activePlayback?.source?.id,
                                    mediaItem = continueEntry?.item ?: MediaItem(
                                        id = id,
                                        mediaType = mediaType,
                                        title = title,
                                    ),
                                    season = season,
                                    episode = episode,
                                    returnToPlayer = false,
                                ),
                            )
                            navController.navigate(TvRoutes.SOURCE_CHOOSER)
                        },
                        onOpenDetail = { item ->
                            navController.navigate(TvRoutes.detail(item.mediaType, item.id))
                        },
                        onContextMenu = { target ->
                            state = state.copy(contextMenuTarget = target)
                        },
                        onLaunchPendingPlayback = { title, imdbId, playedSeason, playedEpisode ->
                            val playbackItem = continueEntry?.item ?: MediaItem(
                                id = id,
                                mediaType = mediaType,
                                title = title,
                            )
                            val activeSeason = if (mediaType == "tv") (playedSeason ?: continueEntry?.season ?: 1) else null
                            val activeEpisode = if (mediaType == "tv") (playedEpisode ?: continueEntry?.episode ?: 1) else null
                            val resumeMs = if (
                                mediaType != "tv" ||
                                (continueEntry?.season == activeSeason && continueEntry?.episode == activeEpisode)
                            ) {
                                continueEntry?.positionMs ?: 0L
                            } else {
                                0L
                            }
                            state = state.copy(
                                activePlayback = ActivePlaybackSession(
                                    title = title,
                                    source = placeholderStreamSource(title, id, activeSeason, activeEpisode),
                                    info = emptyActiveStreamInfo(),
                                    mediaItem = playbackItem,
                                    season = activeSeason,
                                    episode = activeEpisode,
                                    episodeSubtitle = if (activeSeason != null && activeEpisode != null) {
                                        "S%02dE%02d".format(activeSeason, activeEpisode)
                                    } else {
                                        null
                                    },
                                    initialPositionMs = resumeMs,
                                    availableSources = emptyList(),
                                    pendingResolve = true,
                                    imdbId = imdbId,
                                ),
                            )
                            navController.navigate(TvRoutes.PLAYER) {
                                launchSingleTop = true
                            }
                        },
                        onPlayStream = { title, source, info, allSources, playedSeason, playedEpisode ->
                            val playbackItem = continueEntry?.item ?: MediaItem(
                                id = id,
                                mediaType = mediaType,
                                title = title,
                            )
                            val activeSeason = if (mediaType == "tv") (playedSeason ?: continueEntry?.season ?: 1) else null
                            val activeEpisode = if (mediaType == "tv") (playedEpisode ?: continueEntry?.episode ?: 1) else null
                            val resumeMs = if (
                                mediaType != "tv" ||
                                (continueEntry?.season == activeSeason && continueEntry?.episode == activeEpisode)
                            ) {
                                continueEntry?.positionMs ?: 0L
                            } else {
                                0L
                            }
                            state = state.copy(
                                activePlayback = ActivePlaybackSession(
                                    title = title,
                                    source = source,
                                    info = info,
                                    mediaItem = playbackItem,
                                    season = activeSeason,
                                    episode = activeEpisode,
                                    episodeSubtitle = if (activeSeason != null && activeEpisode != null) {
                                        "S%02dE%02d".format(activeSeason, activeEpisode)
                                    } else {
                                        null
                                    },
                                    initialPositionMs = resumeMs,
                                    availableSources = allSources,
                                ),
                            )
                            navController.navigate(TvRoutes.PLAYER) {
                                launchSingleTop = true
                            }
                        },
                    )
                }

                composable(TvRoutes.SOURCE_CHOOSER) {
                    val session = state.sourceChooser
                    if (session != null) {
                        var connectingSourceId by remember(session) { mutableStateOf<String?>(null) }
                        var connectingMessage by remember(session) { mutableStateOf<String?>(null) }
                        var errorMessage by remember(session) { mutableStateOf<String?>(null) }
                        var connectJob by remember(session) { mutableStateOf<Job?>(null) }
                        var connectAttemptId by remember(session) { mutableIntStateOf(0) }

                        DisposableEffect(session) {
                            onDispose {
                                connectAttemptId++
                                connectJob?.cancel()
                                connectJob = null
                            }
                        }

                        SourceChooserScreen(
                            title = session.title,
                            subtitle = session.subtitle,
                            sources = session.sources,
                            activeSourceId = session.activeSourceId,
                            connectingSourceId = connectingSourceId,
                            connectingMessage = connectingMessage,
                            errorMessage = errorMessage,
                            onBack = {
                                connectAttemptId++
                                connectJob?.cancel()
                                connectJob = null
                                connectingSourceId = null
                                connectingMessage = null
                                errorMessage = null
                                navController.popBackStack()
                            },
                            onSelectSource = { selected ->
                                if (connectingSourceId != null) return@SourceChooserScreen
                                val provider = selected.httpBackendName?.takeIf { it.isNotBlank() } ?: selected.provider
                                val tierLabel = classifySourceTier(selected).label
                                val attemptId = ++connectAttemptId
                                errorMessage = null
                                connectingSourceId = selected.id
                                connectingMessage = "Connecting to $provider (${selected.quality.uppercase()} · $tierLabel)…"
                                connectJob = scope.launch {
                                    try {
                                        val previousHash = state.activePlayback?.info?.infoHash
                                        val previousSource = state.activePlayback?.source
                                        val info = runCatching {
                                            withTimeoutOrNull(20_000L) {
                                                bridge.startStream(selected)
                                            }
                                        }
                                            .onFailure { if (it is CancellationException) throw it }
                                            .getOrNull()
                                        if (attemptId != connectAttemptId || navController.currentDestination?.route != TvRoutes.SOURCE_CHOOSER) {
                                            return@launch
                                        }
                                        if (info != null) {
                                            if (!previousHash.isNullOrBlank() && previousHash != info.infoHash && previousSource?.isHttpCdn != true) {
                                                runCatching { bridge.stopStream(previousHash) }
                                            }
                                            val prev = state.activePlayback
                                            state = state.copy(
                                                activePlayback = ActivePlaybackSession(
                                                    title = session.title,
                                                    source = selected,
                                                    info = info,
                                                    mediaItem = session.mediaItem ?: prev?.mediaItem,
                                                    season = session.season ?: prev?.season,
                                                    episode = session.episode ?: prev?.episode,
                                                    episodeSubtitle = session.subtitle ?: prev?.episodeSubtitle,
                                                    initialPositionMs = if (session.returnToPlayer) prev?.initialPositionMs ?: 0L else 0L,
                                                    availableSources = session.sources,
                                                    pendingResolve = false,
                                                    imdbId = prev?.imdbId,
                                                    manualLocked = true,
                                                    preferredSource = selected,
                                                ),
                                            )
                                            if (session.returnToPlayer) {
                                                if (!navController.popBackStack(TvRoutes.PLAYER, inclusive = false)) {
                                                    navController.navigate(TvRoutes.PLAYER) {
                                                        launchSingleTop = true
                                                    }
                                                }
                                            } else {
                                                navController.navigate(TvRoutes.PLAYER) {
                                                    popUpTo(TvRoutes.SOURCE_CHOOSER) { inclusive = true }
                                                    launchSingleTop = true
                                                }
                                            }
                                        } else {
                                            errorMessage = "Could not connect to $provider — try another source"
                                        }
                                    } finally {
                                        if (attemptId == connectAttemptId) {
                                            connectingSourceId = null
                                            connectingMessage = null
                                            connectJob = null
                                        }
                                    }
                                }
                            },
                        )
                    }
                }

                composable(TvRoutes.PLAYER) { entry ->
                    val sessionSnapshot = remember(entry.id) { state.activePlayback }
                    val session = state.activePlayback ?: sessionSnapshot
                    if (session == null) {
                        LaunchedEffect(entry.id) {
                            refreshFromPrefs()
                            if (!navController.popBackStack()) {
                                navController.navigate(TvRoutes.HOME) {
                                    popUpTo(0) { inclusive = true }
                                    launchSingleTop = true
                                }
                            }
                        }
                    } else {
                        var hasExited by remember(entry.id) { mutableStateOf(false) }
                        PlayerScreen(
                            bridge = bridge,
                            title = session.title,
                            source = session.source,
                            initialStreamInfo = session.info,
                            episodeSubtitle = session.episodeSubtitle,
                            initialPositionMs = session.initialPositionMs,
                            availableSources = session.availableSources,
                            seekStepSecs = state.settings.seekStepSecs,
                            defaultQuality = state.settings.defaultQuality,
                            preferCdnFirst = state.settings.useCdnFirst,
                            allowTunneling = state.settings.useTunneling,
                            settings = state.settings,
                            onUpdateSettings = ::persistSettings,
                            mediaItem = session.mediaItem,
                            season = session.season,
                            episode = session.episode,
                            pendingResolve = session.pendingResolve,
                            imdbId = session.imdbId,
                            initialManualLocked = session.manualLocked,
                            onSwitchEpisode = { nextS, nextEp, nextSub, nextSrc, nextInfo ->
                                state = state.copy(
                                    activePlayback = state.activePlayback?.copy(
                                        season = nextS,
                                        episode = nextEp,
                                        episodeSubtitle = nextSub,
                                        source = nextSrc,
                                        info = nextInfo,
                                        initialPositionMs = 0L,
                                        pendingResolve = false,
                                    ),
                                )
                            },
                            onSourceSwitched = { switchedSource, switchedInfo ->
                                state = state.copy(
                                    activePlayback = state.activePlayback?.copy(
                                        source = switchedSource,
                                        info = switchedInfo,
                                        pendingResolve = false,
                                    ),
                                )
                            },
                            onOpenSourceChooser = if (session.availableSources.isNotEmpty()) {
                                {
                                    state = state.copy(
                                        sourceChooser = SourceChooserSession(
                                            title = session.title,
                                            subtitle = session.episodeSubtitle,
                                            sources = session.availableSources,
                                            activeSourceId = session.source.id,
                                            mediaItem = session.mediaItem,
                                            season = session.season,
                                            episode = session.episode,
                                            returnToPlayer = true,
                                        ),
                                    )
                                    navController.navigate(TvRoutes.SOURCE_CHOOSER)
                                }
                            } else {
                                null
                            },
                            onProgressUpdate = { posMs, durMs ->
                                val item = session.mediaItem
                                if (item != null && durMs > 0L) {
                                    prefs.recordProgress(
                                        item = item,
                                        positionMs = posMs,
                                        durationMs = durMs,
                                        season = session.season,
                                        episode = session.episode,
                                        profileId = state.activeProfile.id,
                                    )
                                }
                            },
                            onExit = {
                                if (!hasExited) {
                                    hasExited = true
                                    val activeSource = state.activePlayback?.source ?: session.source
                                    val hash = state.activePlayback?.info?.infoHash ?: session.info.infoHash
                                    runCatching { bridge.cancelPreload() }
                                    refreshFromPrefs()
                                    val popped = navController.popBackStack()
                                    if (!popped) {
                                        navController.navigate(TvRoutes.HOME) {
                                            popUpTo(0) { inclusive = true }
                                            launchSingleTop = true
                                        }
                                    }
                                    if (hash.isNotBlank() && !activeSource.isHttpCdn) {
                                        scope.launch { runCatching { bridge.stopStream(hash) } }
                                    }
                                }
                            },
                        )
                    }
                }

                composable(TvRoutes.SETTINGS) {
                    SettingsScreen(
                        settings = state.settings,
                        activeProfile = state.activeProfile,
                        bridgeMode = bridge.activeMode,
                        onUpdateSettings = ::persistSettings,
                        onClearCacheNow = { bridge.clearStreamCache() },
                        onTestHttpBackend = { url -> bridge.testHttpBackend(url) },
                        onOpenRemoteNavMap = { state = state.copy(showRemoteNavMap = true) },
                        onSwitchProfiles = { navController.navigate(TvRoutes.PROFILES) },
                        onBack = { navController.popBackStack() },
                        continueWatchingCount = state.continueWatching.size,
                        myListCount = state.myList.size,
                        onClearContinueWatching = {
                            prefs.clearContinueWatching(state.activeProfile.id)
                            refreshFromPrefs()
                        },
                        onClearMyList = {
                            prefs.clearMyList(state.activeProfile.id)
                            refreshFromPrefs()
                        },
                        onEditActiveProfile = {
                            state = state.copy(
                                profileEdit = ProfileEditSession(
                                    initialProfile = state.activeProfile,
                                    selectedAvatarRes = state.activeProfile.avatarRes,
                                ),
                            )
                        },
                        onTextInputFocusChanged = { focused -> settingsInputFocused = focused },
                        onVerifyDebrid = { provider, apiKey -> bridge.verifyDebridKey(provider, apiKey) },
                        onGetStorageBreakdown = { bridge.getStorageBreakdown() },
                        onClearMetadataCache = {
                            TvBrowseFeedCache.clear()
                            bridge.clearMetadataCache()
                        },
                        onRunSpeedTest = { bridge.runBandwidthSpeedTest() },
                        onExportBackup = { prefs.exportBackupJson() },
                    )
                }

                composable(
                    route = TvRoutes.CHOOSE_AVATAR,
                    arguments = listOf(navArgument("profileId") { type = NavType.StringType }),
                ) {
                    ChooseAvatarScreen(
                        selectedAvatarRes = state.profileEdit?.selectedAvatarRes
                            ?: state.profileEdit?.initialProfile?.avatarRes
                            ?: state.activeProfile.avatarRes,
                        onSelectAvatar = { avatarRes ->
                            state = state.copy(
                                profileEdit = (state.profileEdit ?: ProfileEditSession()).copy(
                                    selectedAvatarRes = avatarRes,
                                ),
                            )
                            navController.popBackStack()
                        },
                        onBack = { navController.popBackStack() },
                    )
                }
            }
        }

        // Persistent collapsed left rail is purely visual (non-focusable) so D-pad Left/Up/Down
        // from content screens can never land in a half-focused icon state; Back opens ExpandedNavSidebar.
        if (showLeftRail) {
            TvLeftRail(
                activeTab = activeTab,
                activeProfile = state.activeProfile,
                showAnimeTab = state.settings.showAnimeTab,
                onSelectTab = ::selectTab,
                onExpandNav = ::expandSidebar,
                onEnterContent = ::enterContentFromRail,
                isFullBleed = isFullBleedHeroRoute,
                isSidebarExpanded = sidebarOpen,
                modifier = Modifier
                    .align(Alignment.CenterStart)
                    .velvetBlockFocusWhen(true)
                    .focusGroup(),
            )
        }

        // Hoisted expanded sidebar overlay with strict focus isolation while visible.
        Box(
            modifier = Modifier
                .fillMaxSize()
                .velvetBlockFocusWhen(!sidebarOpen)
                .focusProperties {
                    if (sidebarOpen) {
                        exit = { FocusRequester.Cancel }
                    }
                }
                .focusGroup(),
        ) {
            ExpandedNavSidebar(
                visible = sidebarOpen,
                activeTab = activeTab,
                activeProfile = state.activeProfile,
                showAnimeTab = state.settings.showAnimeTab,
                initialFocusRequester = sidebarFocusRequester,
                onSelectTab = ::selectTab,
                onOpenProfiles = {
                    state = state.copy(navExpanded = false)
                    navController.navigate(TvRoutes.PROFILES)
                },
                onDismiss = ::collapseSidebar,
            )
        }

        if (menuTarget != null) {
            val inMyList = prefs.isInMyList(menuTarget.item.mediaType, menuTarget.item.id, state.activeProfile.id)
            val isWatched = prefs.isWatched(
                menuTarget.item.mediaType,
                menuTarget.item.id,
                menuTarget.season,
                menuTarget.episode,
                state.activeProfile.id,
            )
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .focusGroup()
                    .focusProperties { exit = { FocusRequester.Cancel } },
            ) {
                ContextMenuDialog(
                    target = menuTarget,
                    inMyList = inMyList,
                    isWatched = isWatched,
                    onResume = {
                        state = state.copy(contextMenuTarget = null)
                        navController.navigate(TvRoutes.detail(menuTarget.item.mediaType, menuTarget.item.id))
                    },
                    onGoToSeries = {
                        state = state.copy(contextMenuTarget = null)
                        navController.navigate(TvRoutes.detail(menuTarget.item.mediaType, menuTarget.item.id))
                    },
                    onToggleMyList = {
                        prefs.toggleMyList(menuTarget.item, state.activeProfile.id)
                        state = state.copy(contextMenuTarget = null)
                        refreshFromPrefs()
                    },
                    onMarkWatched = {
                        prefs.markWatched(
                            menuTarget.item.mediaType,
                            menuTarget.item.id,
                            menuTarget.season,
                            menuTarget.episode,
                            state.activeProfile.id,
                        )
                        state = state.copy(contextMenuTarget = null)
                        refreshFromPrefs()
                    },
                    onRemoveFromRow = if (menuTarget.isContinueWatching) {
                        {
                            prefs.removeFromContinueWatching(
                                menuTarget.item.mediaType,
                                menuTarget.item.id,
                                state.activeProfile.id,
                            )
                            state = state.copy(contextMenuTarget = null)
                            refreshFromPrefs()
                        }
                    } else {
                        null
                    },
                    onDismiss = { state = state.copy(contextMenuTarget = null) },
                )
            }
        }

        if (showingEditModal) {
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .focusGroup()
                    .focusProperties { exit = { FocusRequester.Cancel } },
            ) {
                EditProfileModal(
                    initialProfile = editSession!!.initialProfile,
                    selectedAvatarRes = editSession.selectedAvatarRes,
                    canDelete = editSession.initialProfile != null && state.profiles.size > 1,
                    onChooseAvatar = {
                        val profileId = editSession.initialProfile?.id ?: "new"
                        navController.navigate(TvRoutes.chooseAvatar(profileId))
                    },
                    onSave = { saved ->
                        if (editSession.initialProfile == null) {
                            prefs.addProfile(
                                name = saved.name,
                                avatarRes = saved.avatarRes,
                                avatarBgHex = saved.avatarBgHex,
                                isKids = saved.isKids,
                                pinHash = saved.pinHash,
                            )
                        } else {
                            prefs.updateProfile(saved)
                        }
                        state = state.copy(profileEdit = null)
                        refreshFromPrefs()
                    },
                    onDelete = { toDelete ->
                        prefs.deleteProfile(toDelete.id)
                        state = state.copy(profileEdit = null)
                        refreshFromPrefs()
                    },
                    onDismiss = { state = state.copy(profileEdit = null) },
                    onTextInputFocusChanged = { focused -> profileInputFocused = focused },
                )
            }
        }

        if (state.showRemoteNavMap) {
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .focusGroup()
                    .focusProperties { exit = { FocusRequester.Cancel } },
            ) {
                RemoteNavMapDialog(
                    onDismiss = { state = state.copy(showRemoteNavMap = false) },
                )
            }
        }

        // Back / Backspace handler ordering (last enabled wins):
        // 1. Root browse tabs (or when backstack cannot pop): Back / Backspace opens expanded sidebar directly.
        val canPopBackStack = navController.previousBackStackEntry != null
        val rootBackOpensSidebar = TvRoutes.shouldOpenSidebarOnBack(
            route = effectiveRoute,
            sidebarOpen = sidebarOpen,
            hasOverlay = hasModalOverlay || modalFocusState.hasActiveModal,
            canPopBackStack = canPopBackStack,
        )
        BackHandler(enabled = rootBackOpensSidebar) { expandSidebar() }

        // 2. Hoisted overlays & sidebar dismiss cleanly.
        BackHandler(enabled = sidebarOpen) { collapseSidebar() }
        BackHandler(enabled = showingEditModal) { state = state.copy(profileEdit = null) }
        BackHandler(enabled = menuTarget != null) { state = state.copy(contextMenuTarget = null) }
        BackHandler(enabled = state.showRemoteNavMap) { state = state.copy(showRemoteNavMap = false) }
            }
        }
    }
}
