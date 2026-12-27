package com.velvet.tv.model

import kotlinx.serialization.Serializable

/**
 * Unified camelCase JSON contracts matching crates/velvet-core/src/models.rs exactly.
 */

@Serializable
data class MediaItem(
    val id: Long,
    val mediaType: String, // "movie" | "tv"
    val title: String,
    val overview: String = "",
    val posterUrl: String? = null,
    val backdropUrl: String? = null,
    val releaseDate: String? = null,
    val year: String? = null,
    val rating: Double = 0.0,
    val voteCount: Long = 0L,
    val genreIds: List<Long> = emptyList(),
    val logoUrl: String? = null,
)

@Serializable
data class CatalogRow(
    val title: String,
    val items: List<MediaItem> = emptyList(),
    val sourceKey: String? = null,
)

@Serializable
data class HomeFeed(
    val hero: MediaItem? = null,
    val heroPool: List<MediaItem> = emptyList(),
    val trendingAll: List<MediaItem> = emptyList(),
    val trendingMovies: List<MediaItem> = emptyList(),
    val trendingTv: List<MediaItem> = emptyList(),
    val topRatedMovies: List<MediaItem> = emptyList(),
    val topRatedTv: List<MediaItem> = emptyList(),
    val nowPlaying: List<MediaItem> = emptyList(),
)

@Serializable
data class CastMember(
    val id: Long,
    val name: String,
    val character: String = "",
    val profileUrl: String? = null,
)

@Serializable
data class SeasonSummary(
    val seasonNumber: Int,
    val name: String,
    val episodeCount: Int,
    val airDate: String? = null,
    val posterUrl: String? = null,
)

@Serializable
data class EpisodeItem(
    val episodeNumber: Int,
    val seasonNumber: Int,
    val name: String,
    val overview: String = "",
    val stillUrl: String? = null,
    val airDate: String? = null,
    val runtime: Int? = null,
    val rating: Double = 0.0,
)

@Serializable
data class MediaDetail(
    val id: Long,
    val mediaType: String,
    val imdbId: String? = null,
    val title: String,
    val englishTitle: String? = null,
    val trailerKey: String? = null,
    val tagline: String? = null,
    val imdbRating: String? = null,
    val imdbVotes: String? = null,
    val matchPercent: Int? = null,
    val runtimeMins: Int? = null,
    val overview: String = "",
    val posterUrl: String? = null,
    val backdropUrl: String? = null,
    val logoUrl: String? = null,
    val releaseDate: String? = null,
    val year: String? = null,
    val runtime: Int? = null,
    val rating: Double = 0.0,
    val voteCount: Long = 0L,
    val genres: List<String> = emptyList(),
    val cast: List<CastMember> = emptyList(),
    val seasons: List<SeasonSummary> = emptyList(),
    val recommendations: List<MediaItem> = emptyList(),
    val collectionName: String? = null,
    val collectionItems: List<MediaItem> = emptyList(),
    val directors: List<String> = emptyList(),
    val studios: List<String> = emptyList(),
    val originalLanguage: String? = null,
)

@Serializable
data class StreamSource(
    val id: String,
    val infoHash: String = "",
    val fileIdx: Int? = null,
    val title: String,
    val provider: String,
    val quality: String,          // "4K", "1080p", "720p", "SD"
    val hdr: String? = null,      // "DV + HDR", "DV", "HDR10+", "HDR"
    val codec: String? = null,    // "HEVC", "AV1", "H.264"
    val audio: String? = null,    // "Atmos", "DDP5.1", "DTS", "AAC"
    val sizeLabel: String? = null,
    val sizeBytes: Long? = null,
    val seeders: Int = 0,
    val filename: String? = null,
    val score: Long = 0L,
    val isBrowserFriendly: Boolean = false,
    val trackers: List<String> = emptyList(),
    val directUrl: String? = null,
    val httpHeaders: List<List<String>> = emptyList(),
    val isHttpCdn: Boolean = false,
    val httpBackendName: String? = null,
    val isDebridCached: Boolean = false,
) {
    fun httpHeadersMap(): Map<String, String> =
        httpHeaders.mapNotNull { pair ->
            if (pair.size >= 2 && pair[0].isNotBlank()) pair[0] to pair[1] else null
        }.toMap()
}

@Serializable
data class HttpBackendItem(
    val name: String,
    val url: String,
    val enabled: Boolean = true,
    val kind: String = "http", // "http" | "native_cdn" | "addon"
    val latencyMs: Long? = null,
    val builtin: Boolean = false,
)

@Serializable
data class ActiveStreamInfo(
    val infoHash: String,
    val fileIdx: Int,
    val fileName: String,
    val fileSize: Long,
    val streamUrl: String,
    val downloadedBytes: Long,
    val downloadSpeedMbps: Double,
    val peersLive: Int,
    val progressPct: Double,
    val state: String,
)

@Serializable
data class StartStreamRequest(
    val infoHash: String,
    val fileIdx: Int? = null,
    val trackers: List<String> = emptyList(),
)

// --- M11 TV App Models ---

@Serializable
data class TvProfile(
    val id: String,
    val name: String,
    val avatarRes: String = "avatar_1",
    val avatarBgHex: Long = 0xFF1F2937L,
    val isKids: Boolean = false,
    val pinHash: String? = null,
)

@Serializable
enum class UserReaction {
    NONE,
    DISLIKE,
    LIKE,
    LOVE,
}

@Serializable
data class TvMediaTrailer(
    val url: String,
    val userAgent: String? = null,
)

@Serializable
data class TvSettings(
    // Playback
    val playBehavior: String = "auto_best",          // "auto_best" | "ask_source"
    val defaultQuality: String = "auto",             // "auto" | "4k" | "1440p" | "1080p" | "720p"
    val autoCapQualityToScreen: Boolean = true,
    val seekStepSecs: Int = 10,                      // 5 | 10 | 15 | 30
    val autoPlayNext: Boolean = true,
    val nextEpCountdownSecs: Int = 10,               // 0 | 5 | 10 | 15 | 20 | 30
    val showSkipButton: Boolean = true,
    val autoSkipIntro: Boolean = false,
    val autoSkipRecap: Boolean = false,
    val autoSkipCredits: Boolean = false,
    val autoHideSkipSecs: Int = 10,                  // 0 | 5 | 10 | 15 | 30
    val theintrodbApiKey: String = "",
    val detailTrailerAutoplay: Boolean = true,
    val hoverPreviewDwellMs: Int = 800,              // 0 | 400 | 600 | 800 | 1000 | 1500
    val preferHdr: Boolean = true,
    val useTunneling: Boolean = false,
    val hwDecode: Boolean = true,
    val audioPassthrough: Boolean = false,
    val audioNightMode: Boolean = false,
    val osdHideDelayMs: Int = 4000,                  // 2000 | 3000 | 4000 | 5000 | 8000
    // Languages & Subtitles
    val appLanguage: String = "en",                  // "en" | "es" | "fr" | "id" | "ko" | "ja" | "zh"
    val audioLang: String = "en",                    // "original" | "en" | "id" | "es" | "fr" | "ja" | "ko" | "zh"
    val subtitleLang: String = "en",                 // "off" | "en" | "id" | "es" | "fr" | "ja" | "ko" | "zh"
    val subtitleListLanguages: List<String> = listOf("en", "id", "es", "fr", "ja", "ko", "zh"),
    val subtitleSourcePriority: String = "embedded_first", // "opensubtitles_first" | "embedded_first" | "local_first"
    val subtitleFontSize: Int = 22,                  // 18..36
    val subtitleOffsetMs: Int = 0,                   // -5000..+5000
    val subFontStyle: String = "sans",               // "sans" | "serif" | "mono" | "rounded" | "bold_sans"
    val subColor: String = "#FFFFFF",                // "#FFFFFF" | "#FDE047" | "#67E8F9" | "#6EE7B7" | "#FDA4AF"
    val subAlignment: String = "center",             // "left" | "center" | "right"
    val subEdgeStyle: String = "drop_shadow",        // "none" | "outline" | "drop_shadow" | "raised" | "depressed"
    val subBgOpacity: Int = 0,                       // 0 | 25 | 50 | 75 | 100
    val subOutlineSize: Int = 2,                     // 0..5
    val subVerticalMargin: Int = 36,                 // 16 | 36 | 60 | 90
    // Sources, Debrid, P2P & Library
    val debridProvider: String = "none",             // "none" | "realdebrid" | "torbox" | "alldebrid"
    val debridApiKey: String = "",
    val useCdnFirst: Boolean = true,
    val httpStreamsEnabled: Boolean = true,
    val httpAutoSortByLatency: Boolean = true,
    val excludeCamTs: Boolean = true,
    val prefer4kDebridOverHttp: Boolean = false,
    val maxStreamGb: Int = 0,                        // 0 | 5 | 10 | 20 | 40 | 80
    val preferCodec: String = "any",                 // "any" | "hevc" | "av1" | "h264"
    val p2pPort: Int = 0,                            // 0 = Auto
    val p2pMaxConcurrent: Int = 4,                   // 1..8
    val p2pPeerLimit: Int = 64,                      // 16..256
    val httpBackends: List<HttpBackendItem> = emptyList(),
    val showImdbBadge: Boolean = true,
    val showTmdbBadge: Boolean = true,
    val showTop10Row: Boolean = true,
    val showSourcesInDetail: Boolean = true,
    val countryAutoDetect: Boolean = true,
    val countryOverride: String = "",                // "" = Auto, else ISO-3166 alpha-2
    val tmdbApiKey: String = "",
    // Appearance
    val surfaceTheme: String = "pure_black",         // "pure_black" | "cinema_obsidian" | "graphite_slate"
    val accentColorHex: String = "#FFFFFF",
    val uiScalePct: Int = 100,                       // 90 | 100 | 110 | 120
    val reduceMotionMode: String = "auto",           // "auto" | "on" | "off"
    val showAnimeTab: Boolean = true,
    val monochromeUi: Boolean = true,
    // System, Cache & Updates (no offline downloads)
    val cacheLimitMb: Int = 1024,                    // 512 | 1024 | 2048 | 4096
    val cacheTtlHours: Int = 24,                     // 12 | 24 | 168 | 0 (forever)
    val deleteAfterWatch: Boolean = false,
    val lowStorageMode: Boolean = false,
    val clearCacheOnExit: Boolean = true,
    val perfHud: Boolean = false,
    val checkUpdatesOptIn: Boolean = true,
)

enum class TvNavTab {
    Search,
    Home,
    Discover,
    NewPopular,
    TvShows,
    Movies,
    Anime,
    MyList,
    Settings,
}

@Serializable
data class AnimeFilter(
    val kind: String = "All",     // "All" | "Series" | "Movie"
    val season: String = "All",   // "All" | "Winter" | "Spring" | "Summer" | "Fall"
    val year: Int? = null,
)

@Serializable
data class DiscoverGenre(
    val id: Int,
    val name: String,
)

data class ContextMenuTarget(
    val item: MediaItem,
    val isContinueWatching: Boolean = false,
    val season: Int? = null,
    val episode: Int? = null,
)

data class AudioTrackOption(
    val id: String,
    val label: String,
    val language: String,
    val channels: String? = null,
    val isSelected: Boolean = false,
)

data class SubtitleTrackOption(
    val id: String,
    val label: String,
    val language: String,
    val isOff: Boolean = false,
    val isSelected: Boolean = false,
)

@Serializable
data class SubtitleVariant(
    val id: String,
    val label: String,
    val url: String? = null,
    val isSelected: Boolean = false,
)

@Serializable
data class ExternalSubtitleItem(
    val id: String,
    val langCode: String,
    val langName: String,
    val displayName: String,
    val url: String,
    val provider: String,
    val isSdh: Boolean = false,
    val isSynced: Boolean = false,
    val score: Int = 0,
    val releaseName: String? = null,
    val format: String = "srt",
)
