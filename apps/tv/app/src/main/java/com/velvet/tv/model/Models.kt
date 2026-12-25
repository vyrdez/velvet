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
)

@Serializable
data class HomeFeed(
    val hero: MediaItem? = null,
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
data class TvSettings(
    // Playback
    val defaultQuality: String = "auto",           // "auto" | "4k" | "1440p" | "1080p" | "720p"
    val seekStepSecs: Int = 10,                    // 5 | 10 | 15 | 30
    val autoPlayNext: Boolean = true,
    val autoSkipIntro: Boolean = false,
    val autoSkipRecap: Boolean = false,
    val autoSkipCredits: Boolean = false,
    val preferHdr: Boolean = true,
    val useTunneling: Boolean = false,
    val hwDecode: Boolean = true,
    // Audio & Subtitles
    val audioLang: String = "en",
    val subtitleLang: String = "en",
    val subtitleSourcePriority: String = "embedded_first", // "embedded_first" | "external_first"
    val subtitleFontSize: Int = 22,
    val subtitleOffsetMs: Int = 0,
    // Sources & CDN
    val useCdnFirst: Boolean = true,
    val httpStreamsEnabled: Boolean = true,
    val httpAutoSortByLatency: Boolean = true,
    val excludeCamTs: Boolean = true,
    val prefer4kDebridOverHttp: Boolean = false,
    val maxStreamGb: Int = 0,                      // 0 = unlimited
    val preferCodec: String = "any",               // "any" | "hevc" | "av1"
    val httpBackends: List<HttpBackendItem> = emptyList(),
    // Appearance & Language
    val appLanguage: String = "en",                // "en" | "es" | "fr" | "id" | "ko" | "ja" | "zh"
    val reduceMotionMode: String = "auto",         // "auto" | "on" | "off"
    val showAnimeTab: Boolean = true,
    val monochromeUi: Boolean = true,
    // Cache & Storage (no offline downloads)
    val cacheLimitMb: Int = 1024,                  // 512 | 1024 | 2048 | 4096
    val lowStorageMode: Boolean = false,
    val clearCacheOnExit: Boolean = true,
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

data class SubtitleVariant(
    val id: String,
    val label: String,
    val url: String? = null,
    val isSelected: Boolean = false,
)
