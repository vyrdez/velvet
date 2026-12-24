package com.velvet.tv

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.navigation.NavHostController
import androidx.navigation.NavType
import androidx.navigation.compose.NavHost
import androidx.navigation.compose.composable
import androidx.navigation.compose.currentBackStackEntryAsState
import androidx.navigation.compose.rememberNavController
import androidx.navigation.navArgument
import com.velvet.tv.data.TvPreferences
import com.velvet.tv.data.VelvetCoreBridge
import com.velvet.tv.model.ContextMenuTarget
import com.velvet.tv.model.MediaItem
import com.velvet.tv.model.TvNavTab
import com.velvet.tv.theme.VelvetPureBlack
import com.velvet.tv.theme.VelvetTvTheme
import com.velvet.tv.ui.AnimeScreen
import com.velvet.tv.ui.ChooseAvatarScreen
import com.velvet.tv.ui.ContextMenuDialog
import com.velvet.tv.ui.DetailScreen
import com.velvet.tv.ui.DiscoverScreen
import com.velvet.tv.ui.EditProfileModal
import com.velvet.tv.ui.ExpandedNavSidebar
import com.velvet.tv.ui.HomeScreen
import com.velvet.tv.ui.MoviesScreen
import com.velvet.tv.ui.MyListScreen
import com.velvet.tv.ui.PlayerScreen
import com.velvet.tv.ui.ProfilePickerScreen
import com.velvet.tv.ui.RemoteNavMapDialog
import com.velvet.tv.ui.SearchScreen
import com.velvet.tv.ui.SettingsScreen
import com.velvet.tv.ui.SourceChooserScreen
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch

class MainActivity : ComponentActivity() {
    private lateinit var bridge: VelvetCoreBridge
    private lateinit var prefs: TvPreferences
    private val lifecycleScope = CoroutineScope(SupervisorJob() + Dispatchers.IO)

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)

        bridge = VelvetCoreBridge(applicationContext)
        prefs = TvPreferences(applicationContext)

        val initialLimit = prefs.effectiveCacheLimitMb(prefs.getSettings())
        lifecycleScope.launch {
            runCatching { bridge.applyCacheLimit(initialLimit) }
        }

        val startRoute = TvRoutes.sanitizeStartRoute(intent?.getStringExtra(TvRoutes.EXTRA_START_ROUTE))

        setContent {
            VelvetTvTheme {
                Box(
                    modifier = Modifier
                        .fillMaxSize()
                        .background(VelvetPureBlack)
                ) {
                    VelvetTvApp(
                        bridge = bridge,
                        prefs = prefs,
                        startRoute = startRoute,
                    )
                }
            }
        }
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

@Composable
private fun VelvetTvApp(
    bridge: VelvetCoreBridge,
    prefs: TvPreferences,
    startRoute: String,
) {
    val navController = rememberNavController()
    val scope = rememberCoroutineScope()
    val backStackEntry by navController.currentBackStackEntryAsState()
    val currentRoute = backStackEntry?.destination?.route
    val activeTab = TvRoutes.tabForRoute(currentRoute)

    var state by remember { mutableStateOf(VelvetTvAppState.loadFrom(prefs)) }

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

    fun selectTab(tab: TvNavTab) {
        state = state.copy(navExpanded = false)
        navController.navigateSingleTop(TvRoutes.fromTab(tab))
    }

    fun openContextMenu(item: MediaItem, isContinueWatching: Boolean) {
        state = state.copy(
            contextMenuTarget = ContextMenuTarget(
                item = item,
                isContinueWatching = isContinueWatching,
            )
        )
    }

    Box(modifier = Modifier.fillMaxSize()) {
        NavHost(
            navController = navController,
            startDestination = startRoute,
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
                            )
                        )
                    },
                    onAddProfile = {
                        state = state.copy(profileEdit = ProfileEditSession())
                    },
                )
            }

            composable(TvRoutes.HOME) {
                HomeScreen(
                    bridge = bridge,
                    activeTab = TvNavTab.Home,
                    continueWatching = state.continueWatching,
                    activeProfile = state.activeProfile,
                    onSelectTab = ::selectTab,
                    onExpandNav = { state = state.copy(navExpanded = true) },
                    onOpenDetail = { mediaType, id ->
                        navController.navigate(TvRoutes.detail(mediaType, id))
                    },
                    onContextMenu = ::openContextMenu,
                )
            }

            composable(TvRoutes.DISCOVER) {
                DiscoverScreen(
                    bridge = bridge,
                    activeProfile = state.activeProfile,
                    onSelectTab = ::selectTab,
                    onExpandNav = { state = state.copy(navExpanded = true) },
                    onOpenDetail = { mediaType, id ->
                        navController.navigate(TvRoutes.detail(mediaType, id))
                    },
                    onContextMenu = ::openContextMenu,
                )
            }

            composable(TvRoutes.NEW_POPULAR) {
                HomeScreen(
                    bridge = bridge,
                    activeTab = TvNavTab.NewPopular,
                    continueWatching = state.continueWatching,
                    activeProfile = state.activeProfile,
                    onSelectTab = ::selectTab,
                    onExpandNav = { state = state.copy(navExpanded = true) },
                    onOpenDetail = { mediaType, id ->
                        navController.navigate(TvRoutes.detail(mediaType, id))
                    },
                    onContextMenu = ::openContextMenu,
                )
            }

            composable(TvRoutes.TV_SHOWS) {
                HomeScreen(
                    bridge = bridge,
                    activeTab = TvNavTab.TvShows,
                    continueWatching = state.continueWatching,
                    activeProfile = state.activeProfile,
                    onSelectTab = ::selectTab,
                    onExpandNav = { state = state.copy(navExpanded = true) },
                    onOpenDetail = { mediaType, id ->
                        navController.navigate(TvRoutes.detail(mediaType, id))
                    },
                    onContextMenu = ::openContextMenu,
                )
            }

            composable(TvRoutes.MOVIES) {
                MoviesScreen(
                    bridge = bridge,
                    activeProfile = state.activeProfile,
                    onSelectTab = ::selectTab,
                    onExpandNav = { state = state.copy(navExpanded = true) },
                    onOpenDetail = { mediaType, id ->
                        navController.navigate(TvRoutes.detail(mediaType, id))
                    },
                    onContextMenu = ::openContextMenu,
                )
            }

            composable(TvRoutes.ANIME) {
                AnimeScreen(
                    bridge = bridge,
                    activeProfile = state.activeProfile,
                    onSelectTab = ::selectTab,
                    onExpandNav = { state = state.copy(navExpanded = true) },
                    onOpenDetail = { mediaType, id ->
                        navController.navigate(TvRoutes.detail(mediaType, id))
                    },
                    onContextMenu = ::openContextMenu,
                )
            }

            composable(TvRoutes.MY_LIST) {
                MyListScreen(
                    items = state.myList,
                    activeProfile = state.activeProfile,
                    onSelectTab = ::selectTab,
                    onExpandNav = { state = state.copy(navExpanded = true) },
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
                    onExpandNav = { state = state.copy(navExpanded = true) },
                    onBack = { navController.popBackStack() },
                    onOpenDetail = { mediaType, id ->
                        navController.navigate(TvRoutes.detail(mediaType, id))
                    },
                    onContextMenu = ::openContextMenu,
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

                DetailScreen(
                    bridge = bridge,
                    mediaType = mediaType,
                    mediaId = id,
                    inMyList = inMyList,
                    resumeSeason = continueEntry?.season,
                    resumeEpisode = continueEntry?.episode,
                    resumeProgressFraction = continueEntry?.progressFraction ?: 0f,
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
                                mediaItem = continueEntry?.item,
                                season = season,
                                episode = episode,
                                returnToPlayer = false,
                            )
                        )
                        navController.navigate(TvRoutes.SOURCE_CHOOSER)
                    },
                    onOpenDetail = { item ->
                        navController.navigate(TvRoutes.detail(item.mediaType, item.id))
                    },
                    onContextMenu = { target ->
                        state = state.copy(contextMenuTarget = target)
                    },
                    onPlayStream = { title, source, info ->
                        state = state.copy(
                            activePlayback = ActivePlaybackSession(
                                title = title,
                                source = source,
                                info = info,
                                mediaItem = continueEntry?.item,
                                season = continueEntry?.season,
                                episode = continueEntry?.episode,
                                initialPositionMs = continueEntry?.positionMs ?: 0L,
                            )
                        )
                        navController.navigate(TvRoutes.PLAYER)
                    },
                )
            }

            composable(TvRoutes.SOURCE_CHOOSER) {
                val session = state.sourceChooser
                if (session != null) {
                    SourceChooserScreen(
                        title = session.title,
                        subtitle = session.subtitle,
                        sources = session.sources,
                        activeSourceId = session.activeSourceId,
                        onBack = { navController.popBackStack() },
                        onSelectSource = { selected ->
                            scope.launch {
                                val previousHash = state.activePlayback?.info?.infoHash
                                val info = runCatching { bridge.startStream(selected) }.getOrNull()
                                if (info != null) {
                                    if (previousHash != null && previousHash != info.infoHash) {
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
                                        )
                                    )
                                    if (session.returnToPlayer) {
                                        navController.popBackStack()
                                    } else {
                                        navController.navigate(TvRoutes.PLAYER) {
                                            popUpTo(TvRoutes.SOURCE_CHOOSER) { inclusive = true }
                                        }
                                    }
                                }
                            }
                        },
                    )
                }
            }

            composable(TvRoutes.PLAYER) {
                val session = state.activePlayback
                if (session != null) {
                    PlayerScreen(
                        bridge = bridge,
                        title = session.title,
                        source = session.source,
                        initialStreamInfo = session.info,
                        episodeSubtitle = session.episodeSubtitle,
                        initialPositionMs = session.initialPositionMs,
                        availableSources = session.availableSources,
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
                                    )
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
                            val hash = session.info.infoHash
                            state = state.copy(activePlayback = null)
                            refreshFromPrefs()
                            scope.launch { runCatching { bridge.stopStream(hash) } }
                            navController.popBackStack()
                        },
                    )
                }
            }

            composable(TvRoutes.SETTINGS) {
                SettingsScreen(
                    settings = state.settings,
                    activeProfile = state.activeProfile,
                    bridgeMode = bridge.activeMode,
                    onUpdateSettings = { updated ->
                        val saved = prefs.updateSettings(updated)
                        val limitMb = prefs.effectiveCacheLimitMb(saved)
                        state = state.copy(settings = saved)
                        scope.launch { runCatching { bridge.applyCacheLimit(limitMb) } }
                    },
                    onClearCacheNow = { bridge.clearStreamCache() },
                    onOpenRemoteNavMap = { state = state.copy(showRemoteNavMap = true) },
                    onSwitchProfiles = { navController.navigate(TvRoutes.PROFILES) },
                    onBack = { navController.popBackStack() },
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
                                selectedAvatarRes = avatarRes
                            )
                        )
                        navController.popBackStack()
                    },
                    onBack = { navController.popBackStack() },
                )
            }
        }

        // Hoisted root overlays / modals
        ExpandedNavSidebar(
            visible = state.navExpanded,
            activeTab = activeTab,
            activeProfile = state.activeProfile,
            onSelectTab = ::selectTab,
            onOpenProfiles = {
                state = state.copy(navExpanded = false)
                navController.navigate(TvRoutes.PROFILES)
            },
            onDismiss = { state = state.copy(navExpanded = false) },
        )

        val menuTarget = state.contextMenuTarget
        if (menuTarget != null) {
            val inMyList = prefs.isInMyList(menuTarget.item.mediaType, menuTarget.item.id, state.activeProfile.id)
            val isWatched = prefs.isWatched(
                menuTarget.item.mediaType,
                menuTarget.item.id,
                menuTarget.season,
                menuTarget.episode,
                state.activeProfile.id,
            )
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

        val editSession = state.profileEdit
        if (editSession != null && currentRoute != TvRoutes.CHOOSE_AVATAR) {
            EditProfileModal(
                initialProfile = editSession.initialProfile,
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
            )
        }

        if (state.showRemoteNavMap) {
            RemoteNavMapDialog(
                onDismiss = { state = state.copy(showRemoteNavMap = false) },
            )
        }
    }
}

