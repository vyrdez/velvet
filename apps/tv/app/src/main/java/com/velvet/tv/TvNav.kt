package com.velvet.tv

import com.velvet.tv.data.TvPreferences
import com.velvet.tv.model.ActiveStreamInfo
import com.velvet.tv.model.ContextMenuTarget
import com.velvet.tv.model.MediaItem
import com.velvet.tv.model.StreamSource
import com.velvet.tv.model.TvNavTab
import com.velvet.tv.model.TvProfile
import com.velvet.tv.model.TvSettings

object TvRoutes {
    const val PROFILES = "profiles"
    const val HOME = "home"
    const val DISCOVER = "discover"
    const val NEW_POPULAR = "new_popular"
    const val TV_SHOWS = "tv_shows"
    const val MOVIES = "movies"
    const val ANIME = "anime"
    const val MY_LIST = "my_list"
    const val SEARCH = "search"
    const val DETAIL = "detail/{mediaType}/{id}"
    const val SOURCE_CHOOSER = "source_chooser"
    const val PLAYER = "player"
    const val SETTINGS = "settings"
    const val CHOOSE_AVATAR = "choose_avatar/{profileId}"

    const val EXTRA_START_ROUTE = "start_route"
    const val LEFT_RAIL_WIDTH_DP = 68
    const val SAFE_MARGIN_X_DP = 24
    const val SAFE_MARGIN_Y_DP = 14

    fun showsLeftRail(route: String?): Boolean = when (route) {
        PLAYER,
        SOURCE_CHOOSER,
        PROFILES,
        CHOOSE_AVATAR,
        null,
        -> false
        else -> true
    }

    fun isRootBrowseTab(route: String?): Boolean = when (route) {
        HOME,
        DISCOVER,
        NEW_POPULAR,
        TV_SHOWS,
        MOVIES,
        ANIME,
        MY_LIST,
        -> true
        else -> false
    }

    fun isFullBleedHeroRoute(route: String?): Boolean = when {
        route == HOME ||
            route == DISCOVER ||
            route == NEW_POPULAR ||
            route == TV_SHOWS ||
            route == MOVIES ||
            route == ANIME ||
            route == DETAIL ||
            route?.startsWith("detail/") == true -> true
        else -> false
    }

    fun shouldOpenSidebarOnBack(
        route: String?,
        sidebarOpen: Boolean,
        hasOverlay: Boolean,
        canPopBackStack: Boolean,
    ): Boolean = showsLeftRail(route) &&
        !sidebarOpen &&
        !hasOverlay &&
        (isRootBrowseTab(route) || !canPopBackStack)

    fun detail(mediaType: String, id: Long): String = "detail/$mediaType/$id"

    fun chooseAvatar(profileId: String): String = "choose_avatar/$profileId"

    fun fromTab(tab: TvNavTab): String = when (tab) {
        TvNavTab.Search -> SEARCH
        TvNavTab.Home -> HOME
        TvNavTab.Discover -> DISCOVER
        TvNavTab.NewPopular -> NEW_POPULAR
        TvNavTab.TvShows -> TV_SHOWS
        TvNavTab.Movies -> MOVIES
        TvNavTab.Anime -> ANIME
        TvNavTab.MyList -> MY_LIST
        TvNavTab.Settings -> SETTINGS
    }

    fun tabForRoute(route: String?): TvNavTab = when (route) {
        SEARCH -> TvNavTab.Search
        HOME -> TvNavTab.Home
        DISCOVER -> TvNavTab.Discover
        NEW_POPULAR -> TvNavTab.NewPopular
        TV_SHOWS -> TvNavTab.TvShows
        MOVIES -> TvNavTab.Movies
        ANIME -> TvNavTab.Anime
        MY_LIST -> TvNavTab.MyList
        SETTINGS -> TvNavTab.Settings
        else -> TvNavTab.Home
    }

    fun sanitizeStartRoute(raw: String?): String = when (raw?.trim()) {
        PROFILES,
        HOME,
        DISCOVER,
        NEW_POPULAR,
        TV_SHOWS,
        MOVIES,
        ANIME,
        MY_LIST,
        SEARCH,
        SETTINGS,
        -> raw.trim()
        else -> HOME
    }
}

data class ActivePlaybackSession(
    val title: String,
    val source: StreamSource,
    val info: ActiveStreamInfo,
    val mediaItem: MediaItem? = null,
    val season: Int? = null,
    val episode: Int? = null,
    val episodeSubtitle: String? = null,
    val initialPositionMs: Long = 0L,
    val availableSources: List<StreamSource> = emptyList(),
    val pendingResolve: Boolean = false,
    val imdbId: String? = null,
    val manualLocked: Boolean = false,
    val preferredSource: StreamSource? = null,
)

data class SourceChooserSession(
    val title: String,
    val subtitle: String? = null,
    val sources: List<StreamSource> = emptyList(),
    val activeSourceId: String? = null,
    val mediaItem: MediaItem? = null,
    val season: Int? = null,
    val episode: Int? = null,
    val returnToPlayer: Boolean = false,
)

data class ProfileEditSession(
    val initialProfile: TvProfile? = null,
    val selectedAvatarRes: String? = null,
)

data class VelvetTvAppState(
    val profiles: List<TvProfile>,
    val activeProfile: TvProfile,
    val settings: TvSettings,
    val myList: List<MediaItem>,
    val continueWatching: List<MediaItem>,
    val navExpanded: Boolean = false,
    val contextMenuTarget: ContextMenuTarget? = null,
    val profileEdit: ProfileEditSession? = null,
    val showRemoteNavMap: Boolean = false,
    val activePlayback: ActivePlaybackSession? = null,
    val sourceChooser: SourceChooserSession? = null,
) {
    companion object {
        fun loadFrom(prefs: TvPreferences): VelvetTvAppState {
            val profiles = prefs.getProfiles()
            val active = prefs.getActiveProfile()
            return VelvetTvAppState(
                profiles = profiles,
                activeProfile = active,
                settings = prefs.getSettings(),
                myList = prefs.getMyList(active.id),
                continueWatching = prefs.getContinueWatching(active.id).map { it.item },
            )
        }
    }
}
