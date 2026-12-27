package com.velvet.tv.data

import android.content.Context
import android.util.Log
import com.velvet.tv.BuildConfig
import com.velvet.tv.model.ActiveStreamInfo
import com.velvet.tv.model.CastMember
import com.velvet.tv.model.EpisodeItem
import com.velvet.tv.model.HomeFeed
import com.velvet.tv.model.HttpBackendItem
import com.velvet.tv.model.MediaDetail
import com.velvet.tv.model.MediaItem
import com.velvet.tv.model.SeasonSummary
import com.velvet.tv.model.StartStreamRequest
import com.velvet.tv.model.StreamSource
import com.velvet.tv.model.TvMediaTrailer
import com.velvet.tv.model.TvSettings
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.withContext
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.encodeToString
import kotlinx.serialization.json.Json
import okhttp3.HttpUrl.Companion.toHttpUrlOrNull
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody
import java.io.IOException
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.TimeUnit
import kotlin.random.Random

/**
 * Native Rust JNI bridge targeting libvelvet_core.so (aarch64-linux-android / arm64-v8a).
 *
 * When libvelvet_core.so is packaged under app/src/main/jniLibs/arm64-v8a/, this object
 * invokes crates/velvet-core directly in-process (embedded librqbit + local 127.0.0.1 HTTP Range
 * server). Until Rust JNI cross-compilation is wired, UnsatisfiedLinkError is caught cleanly
 * and VelvetCoreBridge falls back to LAN velvet-server or direct TMDB/Torrentio HTTP.
 */
object VelvetNativeJni {
    private const val TAG = "VelvetNativeJni"

    val isLoaded: Boolean = try {
        System.loadLibrary("velvet_core")
        true
    } catch (e: UnsatisfiedLinkError) {
        Log.i(TAG, "libvelvet_core.so not packaged yet; using LAN/Direct fallback (${e.message})")
        false
    }

    external fun nativeInit(tmdbApiKey: String, cacheDir: String, streamPort: Int): Boolean
    external fun nativeGetHomeFeed(): String
    external fun nativeSearchMedia(query: String, page: Int): String
    external fun nativeGetMediaDetail(mediaType: String, id: Long): String
    external fun nativeGetSeasonEpisodes(tvId: Long, seasonNumber: Int): String
    external fun nativeResolveStreams(
        mediaType: String,
        imdbId: String,
        season: Int,
        episode: Int,
    ): String
    external fun nativeStartStream(requestJson: String): String
    external fun nativeGetStreamStats(infoHash: String): String
    external fun nativeStopStream(infoHash: String): Boolean
    external fun nativeGetDiscoverFeed(genreId: Int, region: String): String
    external fun nativeGetAnimeFeed(kind: String, season: String, year: Int): String
    external fun nativeGetCategoryFeed(category: String): String
    external fun nativeGetCategoryFeedPage(category: String, page: Int): String
    external fun nativeGetMediaLogoUrl(mediaType: String, id: Long): String
    external fun nativeClearStreamCache(): Boolean
    external fun nativeSetCacheLimitMb(mb: Int): Boolean
    external fun nativeApplyHarborSettings(settingsJson: String): Boolean
    external fun nativeTestHttpBackend(url: String): String
    external fun nativeGetBuiltinBackends(): String
    external fun nativeResolveTrailerUrl(
        trailerKey: String,
        title: String,
        englishTitle: String,
        year: String,
        mediaType: String,
    ): String
    external fun nativeResolveTrailerInfo(
        trailerKey: String,
        title: String,
        englishTitle: String,
        year: String,
        mediaType: String,
    ): String
    external fun nativeVerifyDebridKey(provider: String, apiKey: String): String
    external fun nativeGetStorageBreakdown(): String
    external fun nativeShutdown()
}

@Serializable
data class StorageBreakdown(
    val streamsBytes: Long = 0L,
    val imagesBytes: Long = 0L,
    val totalBytes: Long = 0L,
)

@Serializable
data class DebridVerifyResult(
    val ok: Boolean = false,
    val error: String = "",
)

data class MediaRow(
    val title: String,
    val items: List<MediaItem>,
    val sourceKey: String? = null,
)

data class CategoryFeed(
    val hero: MediaItem? = null,
    val rows: List<MediaRow> = emptyList(),
    val heroPool: List<MediaItem> = emptyList(),
)

enum class BridgeMode(val label: String) {
    NATIVE_JNI("Rust Core"),
    LAN_SERVER("LAN Core"),
    DIRECT_FALLBACK("Direct TMDB"),
}

/**
 * Unified data client for Velvet TV.
 * Priority:
 * 1. In-process Rust JNI (libvelvet_core.so on arm64-v8a)
 * 2. LAN velvet-server (crates/velvet-server on :47900)
 * 3. Direct TMDB v3 + Torrentio HTTP fallback (for immediate browsing & stream discovery)
 */
class VelvetCoreBridge(
    context: Context,
    private val lanServerBaseUrl: String = BuildConfig.VELVET_SERVER_URL.trimEnd('/'),
    private val tmdbApiKey: String = BuildConfig.TMDB_API_KEY,
) {
    private val json = Json {
        ignoreUnknownKeys = true
        isLenient = true
        coerceInputValues = true
    }

    private val http = OkHttpClient.Builder()
        .connectTimeout(10, TimeUnit.SECONDS)
        .readTimeout(20, TimeUnit.SECONDS)
        .writeTimeout(15, TimeUnit.SECONDS)
        .build()

    private val appContext = context.applicationContext
    private val jsonMediaType = "application/json; charset=utf-8".toMediaType()
    private val nativeReady: Boolean
    private val logoCache = ConcurrentHashMap<String, String>() // "" sentinel = negative cache
    private val sessionSeed: Long = System.nanoTime()

    var activeMode: BridgeMode = BridgeMode.LAN_SERVER
        private set

    init {
        nativeReady = if (VelvetNativeJni.isLoaded) {
            runCatching {
                val cacheDir = context.cacheDir.resolve("velvet-cache").apply { mkdirs() }
                VelvetNativeJni.nativeInit(tmdbApiKey, cacheDir.absolutePath, 47910)
            }.getOrDefault(false)
        } else {
            false
        }
        if (nativeReady) {
            activeMode = BridgeMode.NATIVE_JNI
            runCatching {
                val prefs = TvPreferences(appContext)
                var settings = prefs.getSettings()
                if (settings.httpBackends.isEmpty()) {
                    val builtins = getBuiltinBackendsSync()
                    if (builtins.isNotEmpty()) {
                        settings = prefs.updateSettings(settings.copy(httpBackends = builtins))
                    }
                }
                applySettings(settings)
            }
        }
    }

    suspend fun getHomeFeed(): HomeFeed = withContext(Dispatchers.IO) {
        if (nativeReady) {
            return@withContext json.decodeFromString(VelvetNativeJni.nativeGetHomeFeed())
        }
        try {
            val feed = lanGet<HomeFeed>("/api/home")
            activeMode = BridgeMode.LAN_SERVER
            feed
        } catch (lanErr: Exception) {
            if (tmdbApiKey.isNotBlank()) {
                activeMode = BridgeMode.DIRECT_FALLBACK
                directTmdbHomeFeed()
            } else {
                throw IOException(
                    "Unable to reach Velvet LAN server at $lanServerBaseUrl and no TMDB_API_KEY configured.",
                    lanErr,
                )
            }
        }
    }

    suspend fun searchMedia(query: String, page: Int = 1): List<MediaItem> = withContext(Dispatchers.IO) {
        val trimmed = query.trim()
        if (trimmed.isEmpty()) return@withContext emptyList()

        if (nativeReady) {
            return@withContext json.decodeFromString(VelvetNativeJni.nativeSearchMedia(trimmed, page))
        }
        try {
            val results = lanGet<List<MediaItem>>(
                "/api/search",
                mapOf("q" to trimmed, "page" to page.toString()),
            )
            activeMode = BridgeMode.LAN_SERVER
            results
        } catch (lanErr: Exception) {
            if (tmdbApiKey.isNotBlank()) {
                activeMode = BridgeMode.DIRECT_FALLBACK
                directTmdbSearch(trimmed, page)
            } else {
                throw lanErr
            }
        }
    }

    suspend fun getMediaDetail(mediaType: String, id: Long): MediaDetail = withContext(Dispatchers.IO) {
        if (nativeReady) {
            return@withContext json.decodeFromString(VelvetNativeJni.nativeGetMediaDetail(mediaType, id))
        }
        try {
            val detail = lanGet<MediaDetail>("/api/detail/$mediaType/$id")
            activeMode = BridgeMode.LAN_SERVER
            detail
        } catch (lanErr: Exception) {
            if (tmdbApiKey.isNotBlank()) {
                activeMode = BridgeMode.DIRECT_FALLBACK
                directTmdbDetail(mediaType, id)
            } else {
                throw lanErr
            }
        }
    }

    suspend fun getSeasonEpisodes(tvId: Long, seasonNumber: Int): List<EpisodeItem> = withContext(Dispatchers.IO) {
        if (nativeReady) {
            return@withContext json.decodeFromString(
                VelvetNativeJni.nativeGetSeasonEpisodes(tvId, seasonNumber)
            )
        }
        try {
            lanGet("/api/tv/$tvId/season/$seasonNumber")
        } catch (lanErr: Exception) {
            if (tmdbApiKey.isNotBlank()) {
                directTmdbSeason(tvId, seasonNumber)
            } else {
                throw lanErr
            }
        }
    }

    suspend fun resolveStreams(
        mediaType: String,
        imdbId: String,
        season: Int? = null,
        episode: Int? = null,
    ): List<StreamSource> = withContext(Dispatchers.IO) {
        if (nativeReady) {
            return@withContext json.decodeFromString(
                VelvetNativeJni.nativeResolveStreams(
                    mediaType = mediaType,
                    imdbId = imdbId,
                    season = season ?: -1,
                    episode = episode ?: -1,
                )
            )
        }
        try {
            val params = buildMap {
                put("media_type", mediaType)
                put("imdb_id", imdbId)
                if (season != null) put("season", season.toString())
                if (episode != null) put("episode", episode.toString())
            }
            lanGet<List<StreamSource>>("/api/streams", params)
        } catch (_: Exception) {
            directTorrentioStreams(mediaType, imdbId, season, episode)
        }
    }

    suspend fun startStream(source: StreamSource): ActiveStreamInfo = withContext(Dispatchers.IO) {
        val direct = source.directUrl
        if (direct != null && direct.startsWith("http", ignoreCase = true)) {
            Log.i(
                TAG,
                "startStream HTTP/CDN id=${source.id} provider=${source.provider} quality=${source.quality} headers=${source.httpHeaders.size}",
            )
            return@withContext ActiveStreamInfo(
                infoHash = source.id,
                fileIdx = 0,
                fileName = source.filename ?: source.title,
                fileSize = source.sizeBytes ?: 0L,
                streamUrl = direct,
                downloadedBytes = 0L,
                downloadSpeedMbps = 0.0,
                peersLive = 0,
                progressPct = 0.0,
                state = "ready",
            )
        }

        if (source.infoHash.isBlank()) {
            throw IOException("Stream source '${source.title}' has neither directUrl nor infoHash")
        }

        val reqBody = StartStreamRequest(
            infoHash = source.infoHash,
            fileIdx = source.fileIdx,
            trackers = source.trackers,
        )
        if (nativeReady) {
            Log.i(
                TAG,
                "startStream P2P/Debrid hash=${source.infoHash} fileIdx=${source.fileIdx} trackers=${source.trackers.size} debrid=${source.isDebridCached} quality=${source.quality}",
            )
            val nativePayload = NativeStartStreamPayload(
                infoHash = source.infoHash,
                fileIdx = source.fileIdx,
                trackers = source.trackers,
                filename = source.filename,
                isDebridCached = source.isDebridCached,
            )
            try {
                val raw = VelvetNativeJni.nativeStartStream(json.encodeToString(nativePayload))
                val info = json.decodeFromString<ActiveStreamInfo>(raw)
                Log.i(
                    TAG,
                    "startStream READY url=${info.streamUrl} file=${info.fileName} size=${info.fileSize} dl=${info.downloadedBytes} peers=${info.peersLive} state=${info.state}",
                )
                return@withContext info
            } catch (err: Throwable) {
                Log.w(TAG, "startStream FAILED hash=${source.infoHash}: ${err.message}", err)
                throw err
            }
        }

        val info = lanPost<StartStreamRequest, ActiveStreamInfo>("/api/stream/start", reqBody)
        // Rewrite loopback stream URL from LAN velvet-server so the Android TV fetches from LAN host
        val rewrittenUrl = rewriteLoopbackStreamUrl(info.streamUrl)
        info.copy(streamUrl = rewrittenUrl)
    }

    suspend fun getStreamStats(infoHash: String): ActiveStreamInfo? = withContext(Dispatchers.IO) {
        if (nativeReady) {
            return@withContext runCatching {
                val raw = VelvetNativeJni.nativeGetStreamStats(infoHash)
                if (raw.isBlank()) null else json.decodeFromString<ActiveStreamInfo>(raw)
            }.getOrNull()
        }
        runCatching { lanGet<ActiveStreamInfo>("/api/stream/stats/$infoHash") }.getOrNull()
    }

    suspend fun stopStream(infoHash: String) = withContext(Dispatchers.IO) {
        if (nativeReady) {
            runCatching { VelvetNativeJni.nativeStopStream(infoHash) }
            return@withContext
        }
        runCatching {
            val request = Request.Builder()
                .url("$lanServerBaseUrl/api/stream/stop/$infoHash")
                .post("{}".toRequestBody(jsonMediaType))
                .build()
            http.newCall(request).execute().close()
        }
    }

    private data class RowSpec(
        val title: String,
        val sourceKey: String,
        val shuffle: Boolean = true,
    )

    private fun dedupMedia(items: List<MediaItem>): List<MediaItem> {
        val seen = HashSet<String>(items.size)
        return items.filter { seen.add("${it.mediaType}:${it.id}") }
    }

    private fun shuffleForSession(sourceKey: String, items: List<MediaItem>): List<MediaItem> {
        val deduped = dedupMedia(items)
        if (deduped.size <= 1) return deduped
        return deduped.shuffled(Random(sessionSeed xor sourceKey.hashCode().toLong()))
    }

    private fun buildHeroPool(rows: List<MediaRow>, limit: Int = 12): List<MediaItem> {
        val candidates = rows.take(4).flatMap { it.items }
            .ifEmpty { rows.flatMap { it.items } }
        val rich = dedupMedia(candidates).filter { !it.backdropUrl.isNullOrBlank() && it.overview.isNotBlank() }
        val pool = if (rich.isNotEmpty()) rich else dedupMedia(candidates).filter { !it.backdropUrl.isNullOrBlank() }
        return pool.shuffled(Random(sessionSeed xor 0x51A7BEEFL)).take(limit)
    }

    private suspend fun buildCategoryFeed(
        specs: List<RowSpec>,
        prependRows: List<MediaRow> = emptyList(),
    ): CategoryFeed = coroutineScope {
        val fetched = specs.map { spec ->
            async {
                val raw = runCatching { getCategoryFeedPage(spec.sourceKey, 1) }.getOrDefault(emptyList())
                val ordered = if (spec.shuffle) shuffleForSession(spec.sourceKey, raw) else dedupMedia(raw)
                MediaRow(title = spec.title, items = ordered, sourceKey = spec.sourceKey)
            }
        }.map { it.await() }

        val rows = (prependRows + fetched).filter { it.items.isNotEmpty() }
        val pool = buildHeroPool(rows)
        CategoryFeed(
            hero = pool.firstOrNull() ?: rows.firstOrNull()?.items?.firstOrNull(),
            rows = rows,
            heroPool = pool,
        )
    }

    suspend fun getCategoryFeed(category: String): List<MediaItem> = getCategoryFeedPage(category, 1)

    suspend fun getCategoryFeedPage(category: String, page: Int): List<MediaItem> = withContext(Dispatchers.IO) {
        val safePage = page.coerceIn(1, 25)
        if (nativeReady) {
            return@withContext runCatching {
                json.decodeFromString<List<MediaItem>>(
                    VelvetNativeJni.nativeGetCategoryFeedPage(category, safePage)
                )
            }.getOrDefault(emptyList())
        }
        try {
            val items = lanGet<List<MediaItem>>(
                "/api/category/$category",
                mapOf("page" to safePage.toString()),
            )
            activeMode = BridgeMode.LAN_SERVER
            items
        } catch (lanErr: Exception) {
            if (tmdbApiKey.isNotBlank()) {
                activeMode = BridgeMode.DIRECT_FALLBACK
                directTmdbCategory(category, safePage)
            } else {
                throw lanErr
            }
        }
    }

    suspend fun getMediaLogoUrl(mediaType: String, id: Long): String? = withContext(Dispatchers.IO) {
        if (id <= 0L) return@withContext null
        val mt = if (mediaType.trim().lowercase().let { it == "tv" || it == "series" }) "tv" else "movie"
        val cacheKey = "$mt:$id"
        logoCache[cacheKey]?.let { return@withContext it.ifEmpty { null } }

        if (nativeReady) {
            val res = runCatching { VelvetNativeJni.nativeGetMediaLogoUrl(mt, id).trim() }
            if (res.isSuccess) {
                val url = res.getOrDefault("")
                logoCache[cacheKey] = url
                return@withContext url.ifEmpty { null }
            }
            return@withContext null
        }

        if (tmdbApiKey.isNotBlank()) {
            val direct = runCatching { directTmdbLogoUrl(mt, id) }
            if (direct.isSuccess) {
                val url = direct.getOrNull().orEmpty()
                logoCache[cacheKey] = url
                return@withContext url.ifEmpty { null }
            }
        }
        null
    }

    suspend fun getHomeRowsFeed(): CategoryFeed = buildCategoryFeed(
        listOf(
            RowSpec("Trending Now", "trending_all", shuffle = false),
            RowSpec("Popular Movies", "popular_movies"),
            RowSpec("Popular TV Shows", "popular_tv"),
            RowSpec("Latest Releases", "latest_releases", shuffle = false),
            RowSpec("Action", "movie:28"),
            RowSpec("Thriller & Suspense", "movie:53"),
            RowSpec("Sci-Fi", "movie:878"),
            RowSpec("Fantasy", "movie:14"),
            RowSpec("Medieval & Epic Fantasy", "medieval_fantasy_movies"),
            RowSpec("Drama", "movie:18"),
            RowSpec("Crime", "movie:80"),
            RowSpec("Horror", "movie:27"),
            RowSpec("Mystery", "movie:9648"),
            RowSpec("Comedy", "movie:35"),
            RowSpec("Korean Series", "korean_series"),
            RowSpec("Japanese Series", "japanese_series"),
            RowSpec("Asian Hits", "asian_series"),
            RowSpec("Critically Acclaimed", "top_rated_movies"),
        )
    )

    suspend fun getMoviesFeed(): CategoryFeed = buildCategoryFeed(
        listOf(
            RowSpec("Trending Movies", "trending_movies", shuffle = false),
            RowSpec("Now Playing", "now_playing", shuffle = false),
            RowSpec("Action", "movie:28"),
            RowSpec("Adventure", "movie:12"),
            RowSpec("Sci-Fi", "movie:878"),
            RowSpec("Thriller", "movie:53"),
            RowSpec("Fantasy", "movie:14"),
            RowSpec("Medieval Fantasy", "medieval_fantasy_movies"),
            RowSpec("Drama", "movie:18"),
            RowSpec("Crime", "movie:80"),
            RowSpec("Horror", "movie:27"),
            RowSpec("Mystery", "movie:9648"),
            RowSpec("Comedy", "movie:35"),
            RowSpec("Romance", "movie:10749"),
            RowSpec("Korean Cinema", "korean_movies"),
            RowSpec("Japanese Cinema", "japanese_movies"),
            RowSpec("Classic Films", "classics_movies"),
            RowSpec("Top Rated", "top_rated_movies"),
        )
    )

    suspend fun getTvShowsFeed(): CategoryFeed = buildCategoryFeed(
        listOf(
            RowSpec("Trending TV Shows", "trending_tv", shuffle = false),
            RowSpec("On the Air", "on_the_air_tv", shuffle = false),
            RowSpec("Action & Adventure", "action_tv"),
            RowSpec("Drama", "tv:18"),
            RowSpec("Sci-Fi Series", "scifi_tv"),
            RowSpec("Fantasy Series", "fantasy_tv"),
            RowSpec("Medieval Fantasy Series", "medieval_fantasy_tv"),
            RowSpec("Crime Series", "tv:80"),
            RowSpec("Thriller Series", "tv:53"),
            RowSpec("Mystery Series", "tv:9648"),
            RowSpec("Horror Series", "horror_tv"),
            RowSpec("Comedy Series", "tv:35"),
            RowSpec("Korean Series", "korean_series"),
            RowSpec("Japanese Series", "japanese_series"),
            RowSpec("Asian Series", "asian_series"),
            RowSpec("Miniseries", "miniseries_tv"),
            RowSpec("Top Rated Series", "top_rated_tv"),
        )
    )

    suspend fun getNewPopularFeed(): CategoryFeed = buildCategoryFeed(
        listOf(
            RowSpec("Trending Today", "trending_all", shuffle = false),
            RowSpec("Latest Releases", "latest_releases", shuffle = false),
            RowSpec("In Theaters", "now_playing", shuffle = false),
            RowSpec("Upcoming Releases", "upcoming_movies", shuffle = false),
            RowSpec("Airing Today", "airing_today_tv", shuffle = false),
            RowSpec("On the Air", "on_the_air_tv", shuffle = false),
            RowSpec("Trending Movies", "trending_movies"),
            RowSpec("Trending Series", "trending_tv"),
            RowSpec("Popular Movies", "popular_movies"),
            RowSpec("Popular Series", "popular_tv"),
            RowSpec("Airing Anime", "airing_now_anime"),
            RowSpec("Korean Series", "korean_series"),
            RowSpec("Japanese Cinema", "japanese_movies"),
            RowSpec("International Cinema", "international_movies"),
            RowSpec("Top Rated Movies", "top_rated_movies"),
            RowSpec("Top Rated Series", "top_rated_tv"),
        )
    )

    suspend fun getDiscoverRowsFeed(
        genreId: Int? = null,
        region: String = "all",
    ): CategoryFeed {
        val normRegion = region.trim().lowercase().ifBlank { "all" }
        val specs = buildList {
            if (genreId != null && genreId > 0) {
                add(RowSpec("Top Movies in Genre", "movie:$genreId"))
                add(RowSpec("Top Series in Genre", "tv:$genreId"))
            }
            when (normRegion) {
                "korean", "kr" -> {
                    add(RowSpec("Korean Series", "korean_series"))
                    add(RowSpec("Korean Cinema", "korean_movies"))
                }
                "japanese", "jp" -> {
                    add(RowSpec("Japanese Series", "japanese_series"))
                    add(RowSpec("Japanese Cinema", "japanese_movies"))
                }
                "asian" -> {
                    add(RowSpec("Asian Series", "asian_series"))
                    add(RowSpec("Asian Cinema", "asian_movies"))
                }
            }
            add(RowSpec("Trending Worldwide", "trending_all", shuffle = false))
            add(RowSpec("Popular Movies", "popular_movies"))
            add(RowSpec("Popular Series", "popular_tv"))
            add(RowSpec("Action Movies", "movie:28"))
            add(RowSpec("Sci-Fi Movies", "movie:878"))
            add(RowSpec("Thriller Movies", "movie:53"))
            add(RowSpec("Fantasy Movies", "movie:14"))
            add(RowSpec("Drama Series", "tv:18"))
            add(RowSpec("Crime Series", "tv:80"))
            add(RowSpec("Comedy Movies", "movie:35"))
            add(RowSpec("Horror Movies", "movie:27"))
            add(RowSpec("Mystery Series", "tv:9648"))
            add(RowSpec("Korean Series", "korean_series"))
            add(RowSpec("Japanese Series", "japanese_series"))
            add(RowSpec("Asian Cinema", "asian_movies"))
            add(RowSpec("International Cinema", "international_movies"))
            add(RowSpec("Classic Films", "classics_movies"))
            add(RowSpec("Top Rated Movies", "top_rated_movies"))
            add(RowSpec("Top Rated Series", "top_rated_tv"))
        }.distinctBy { it.sourceKey }
        return buildCategoryFeed(specs)
    }

    suspend fun getAnimeRowsFeed(
        kind: String = "seasons",
        season: String = "all",
        year: Int? = null,
    ): CategoryFeed {
        val isMovies = kind.trim().lowercase().startsWith("mov")
        val normSeason = season.trim().lowercase().ifBlank { "all" }
        val filtered = if (normSeason != "all" || (year != null && year > 1900)) {
            val items = runCatching { getAnimeFeed(kind, normSeason, year) }.getOrDefault(emptyList())
            val label = buildString {
                if (normSeason != "all") append(normSeason.replaceFirstChar { it.uppercase() }).append(' ')
                if (year != null && year > 1900) append(year).append(' ')
                append(if (isMovies) "Anime Films" else "Anime")
            }
            if (items.isNotEmpty()) listOf(MediaRow(label, dedupMedia(items), sourceKey = null)) else emptyList()
        } else {
            emptyList()
        }
        val genrePrefix = if (isMovies) "anime_movie_genre" else "anime_genre"
        val specs = if (isMovies) {
            listOf(
                RowSpec("Popular Anime Movies", "anime_popular_movies", shuffle = false),
                RowSpec("Latest Anime Movies", "anime_latest_movies", shuffle = false),
                RowSpec("Top Rated Anime Movies", "anime_top_rated_movies"),
                RowSpec("Action Anime Films", "$genrePrefix:28"),
                RowSpec("Fantasy Anime Films", "$genrePrefix:14"),
                RowSpec("Adventure Anime Films", "$genrePrefix:12"),
                RowSpec("Sci-Fi Anime Films", "$genrePrefix:878"),
                RowSpec("Drama Anime Films", "$genrePrefix:18"),
                RowSpec("Mystery Anime Films", "$genrePrefix:9648"),
                RowSpec("Romance Anime Films", "$genrePrefix:10749"),
                RowSpec("Comedy Anime Films", "$genrePrefix:35"),
                RowSpec("Studio Ghibli", "anime_studio:10342"),
                RowSpec("CoMix Wave Films", "anime_studio:12968"),
                RowSpec("Kyoto Animation", "anime_studio:5438"),
                RowSpec("MAPPA", "anime_studio:21444"),
                RowSpec("Ufotable", "anime_studio:5887"),
                RowSpec("Madhouse", "anime_studio:3464"),
            )
        } else {
            listOf(
                RowSpec("Airing Now", "airing_now_anime", shuffle = false),
                RowSpec("Popular Anime", "anime_popular", shuffle = false),
                RowSpec("Latest Anime", "anime_latest", shuffle = false),
                RowSpec("Top Rated Anime", "anime_top_rated"),
                RowSpec("Action & Adventure", "$genrePrefix:10759"),
                RowSpec("Sci-Fi & Fantasy", "$genrePrefix:10765"),
                RowSpec("Drama", "$genrePrefix:18"),
                RowSpec("Mystery", "$genrePrefix:9648"),
                RowSpec("Comedy", "$genrePrefix:35"),
                RowSpec("MAPPA", "anime_studio:21444"),
                RowSpec("Ufotable", "anime_studio:5887"),
                RowSpec("Madhouse", "anime_studio:3464"),
                RowSpec("Wit Studio", "anime_studio:31058"),
                RowSpec("Bones", "anime_studio:2849"),
                RowSpec("CloverWorks", "anime_studio:121589"),
                RowSpec("A-1 Pictures", "anime_studio:13113"),
                RowSpec("Production I.G", "anime_studio:529"),
                RowSpec("Kyoto Animation", "anime_studio:5438"),
            )
        }
        return buildCategoryFeed(specs, prependRows = filtered)
    }

    suspend fun getAnimeFeed(
        kind: String = "seasons",
        season: String = "all",
        year: Int? = null,
    ): List<MediaItem> = withContext(Dispatchers.IO) {
        val normKind = if (kind.lowercase().startsWith("mov")) "movies" else "seasons"
        val normSeason = season.lowercase().ifBlank { "all" }
        val yearArg = if (year != null && year > 1900) year else 0

        if (nativeReady) {
            return@withContext runCatching {
                json.decodeFromString<List<MediaItem>>(
                    VelvetNativeJni.nativeGetAnimeFeed(normKind, normSeason, yearArg)
                )
            }.getOrDefault(emptyList())
        }
        try {
            val params = buildMap {
                put("kind", normKind)
                put("season", normSeason)
                if (yearArg > 0) put("year", yearArg.toString())
            }
            val items = lanGet<List<MediaItem>>("/api/anime", params)
            activeMode = BridgeMode.LAN_SERVER
            items
        } catch (lanErr: Exception) {
            if (tmdbApiKey.isNotBlank()) {
                activeMode = BridgeMode.DIRECT_FALLBACK
                directTmdbAnime(normKind, normSeason, if (yearArg > 0) yearArg else null)
            } else {
                throw lanErr
            }
        }
    }

    suspend fun getDiscoverFeed(
        genreId: Int? = null,
        region: String = "all",
    ): List<MediaItem> = withContext(Dispatchers.IO) {
        val gid = genreId?.takeIf { it > 0 } ?: 0
        val normRegion = region.trim().lowercase().ifBlank { "all" }

        if (nativeReady) {
            return@withContext runCatching {
                json.decodeFromString<List<MediaItem>>(
                    VelvetNativeJni.nativeGetDiscoverFeed(gid, normRegion)
                )
            }.getOrDefault(emptyList())
        }
        try {
            val params = buildMap {
                if (gid > 0) put("genre_id", gid.toString())
                put("region", normRegion)
            }
            val items = lanGet<List<MediaItem>>("/api/discover", params)
            activeMode = BridgeMode.LAN_SERVER
            items
        } catch (lanErr: Exception) {
            if (tmdbApiKey.isNotBlank()) {
                activeMode = BridgeMode.DIRECT_FALLBACK
                directTmdbDiscover(if (gid > 0) gid else null, normRegion)
            } else {
                throw lanErr
            }
        }
    }

    suspend fun clearStreamCache(): Boolean = withContext(Dispatchers.IO) {
        if (nativeReady) {
            return@withContext runCatching { VelvetNativeJni.nativeClearStreamCache() }.getOrDefault(false)
        }
        runCatching {
            val streamsDir = appContext.cacheDir.resolve("velvet-cache/streams")
            if (streamsDir.exists()) streamsDir.deleteRecursively()
            true
        }.getOrDefault(false)
    }

    suspend fun applyCacheLimit(mb: Int): Boolean = withContext(Dispatchers.IO) {
        if (nativeReady) {
            return@withContext runCatching { VelvetNativeJni.nativeSetCacheLimitMb(mb) }.getOrDefault(false)
        }
        true
    }

    fun applySettings(settings: TvSettings): Boolean {
        if (!nativeReady) return false
        val effectiveCacheMb = if (settings.lowStorageMode) {
            TvPreferences.LOW_STORAGE_CACHE_MB
        } else {
            settings.cacheLimitMb
        }
        val patch = HarborSettingsPatch(
            useCdnFirst = settings.useCdnFirst,
            httpStreamsEnabled = settings.httpStreamsEnabled,
            excludeCamTs = settings.excludeCamTs,
            maxStreamGb = settings.maxStreamGb.coerceAtLeast(0),
            preferHdr = settings.preferHdr,
            preferCodec = settings.preferCodec,
            prefer4kDebridOverHttp = settings.prefer4kDebridOverHttp,
            httpAutoSortByLatency = settings.httpAutoSortByLatency,
            audioLang = settings.audioLang,
            httpBackends = settings.httpBackends,
            debridProvider = settings.debridProvider,
            debridApiKey = settings.debridApiKey,
            p2pPort = settings.p2pPort,
            p2pMaxConcurrent = settings.p2pMaxConcurrent,
            p2pPeerLimit = settings.p2pPeerLimit,
            theintrodbApiKey = settings.theintrodbApiKey,
            countryAutoDetect = settings.countryAutoDetect,
            countryOverride = settings.countryOverride,
            tmdbApiKey = settings.tmdbApiKey,
            cacheTtlHours = settings.cacheTtlHours,
            deleteAfterWatch = settings.deleteAfterWatch,
            subtitleSourcePriority = settings.subtitleSourcePriority,
            autoCapQualityToScreen = settings.autoCapQualityToScreen,
            playBehavior = settings.playBehavior,
            lowStorageMode = settings.lowStorageMode,
            cacheLimitMb = effectiveCacheMb,
        )
        return runCatching {
            VelvetNativeJni.nativeApplyHarborSettings(json.encodeToString(patch))
        }.getOrDefault(false)
    }

    suspend fun verifyDebridKey(provider: String, apiKey: String): DebridVerifyResult =
        withContext(Dispatchers.IO) {
            if (!nativeReady) {
                return@withContext DebridVerifyResult(ok = false, error = "Native core unavailable")
            }
            runCatching {
                val raw = VelvetNativeJni.nativeVerifyDebridKey(provider.trim(), apiKey.trim())
                json.decodeFromString<DebridVerifyResult>(raw)
            }.getOrElse { err ->
                DebridVerifyResult(ok = false, error = err.message ?: "Verification failed")
            }
        }

    suspend fun getStorageBreakdown(): StorageBreakdown = withContext(Dispatchers.IO) {
        if (nativeReady) {
            val parsed = runCatching {
                val raw = VelvetNativeJni.nativeGetStorageBreakdown()
                json.decodeFromString<StorageBreakdown>(raw)
            }.getOrNull()
            if (parsed != null) return@withContext parsed
        }
        val root = appContext.cacheDir.resolve("velvet-cache")
        val streamsBytes = dirSizeBytes(root.resolve("streams"))
        val imagesBytes = dirSizeBytes(appContext.cacheDir.resolve("image_cache")) +
            dirSizeBytes(root.resolve("images"))
        StorageBreakdown(
            streamsBytes = streamsBytes,
            imagesBytes = imagesBytes,
            totalBytes = streamsBytes + imagesBytes,
        )
    }

    suspend fun clearMetadataCache(): Boolean = withContext(Dispatchers.IO) {
        runCatching {
            val imgDir = appContext.cacheDir.resolve("image_cache")
            if (imgDir.exists()) imgDir.deleteRecursively()
            val velvetImgs = appContext.cacheDir.resolve("velvet-cache/images")
            if (velvetImgs.exists()) velvetImgs.deleteRecursively()
            true
        }.getOrDefault(false)
    }

    suspend fun runBandwidthSpeedTest(): Double? = withContext(Dispatchers.IO) {
        runCatching {
            val req = Request.Builder()
                .url("https://speed.cloudflare.com/__down?bytes=2000000")
                .header("User-Agent", "VelvetTV/0.1.0")
                .get()
                .build()
            val t0 = System.nanoTime()
            var totalBytes = 0L
            http.newCall(req).execute().use { resp ->
                if (!resp.isSuccessful) return@runCatching null
                val stream = resp.body?.byteStream() ?: return@runCatching null
                val buf = ByteArray(16 * 1024)
                while (true) {
                    val n = stream.read(buf)
                    if (n <= 0) break
                    totalBytes += n
                }
            }
            val elapsedSec = ((System.nanoTime() - t0).coerceAtLeast(1L)) / 1_000_000_000.0
            (totalBytes * 8.0) / (elapsedSec * 1_000_000.0)
        }.getOrNull()
    }

    private fun dirSizeBytes(dir: java.io.File): Long {
        if (!dir.exists()) return 0L
        return dir.walkTopDown().filter { it.isFile }.sumOf { it.length() }
    }

    suspend fun getBuiltinBackends(): List<HttpBackendItem> = withContext(Dispatchers.IO) {
        getBuiltinBackendsSync()
    }

    private fun getBuiltinBackendsSync(): List<HttpBackendItem> {
        if (!nativeReady) return emptyList()
        return runCatching {
            val raw = VelvetNativeJni.nativeGetBuiltinBackends()
            if (raw.isBlank()) {
                emptyList()
            } else {
                json.decodeFromString<List<HttpBackendItem>>(raw).map { it.copy(builtin = true) }
            }
        }.getOrDefault(emptyList())
    }

    suspend fun testHttpBackend(url: String): String = withContext(Dispatchers.IO) {
        if (!nativeReady) {
            return@withContext """{"ok":false,"name":"","kind":"http","latency_ms":0,"error":"Native core unavailable"}"""
        }
        runCatching {
            VelvetNativeJni.nativeTestHttpBackend(url.trim())
        }.getOrElse { err ->
            """{"ok":false,"name":"","kind":"http","latency_ms":0,"error":"${err.message?.replace("\"", "'").orEmpty()}"}"""
        }
    }

    suspend fun resolveTrailer(detail: MediaDetail): TvMediaTrailer? = withContext(Dispatchers.IO) {
        if (!nativeReady) return@withContext null
        val resolved = runCatching {
            val raw = VelvetNativeJni.nativeResolveTrailerInfo(
                trailerKey = detail.trailerKey.orEmpty(),
                title = detail.title,
                englishTitle = detail.englishTitle.orEmpty(),
                year = detail.year.orEmpty(),
                mediaType = detail.mediaType,
            ).trim()
            if (raw.startsWith("{")) {
                val dto = json.decodeFromString<NativeTrailerInfoDto>(raw)
                dto.url.trim().takeIf { it.startsWith("http", ignoreCase = true) }?.let { url ->
                    TvMediaTrailer(
                        url = url,
                        userAgent = dto.userAgent.takeIf { it.isNotBlank() } ?: TRAILER_USER_AGENT,
                    )
                }
            } else {
                null
            }
        }.getOrNull()
        if (resolved != null) {
            Log.i(TAG, "resolveTrailer OK title=${detail.title} hls=${resolved.url.contains("m3u8", ignoreCase = true)}")
            return@withContext resolved
        }
        val fallbackUrl = runCatching {
            VelvetNativeJni.nativeResolveTrailerUrl(
                trailerKey = detail.trailerKey.orEmpty(),
                title = detail.title,
                englishTitle = detail.englishTitle.orEmpty(),
                year = detail.year.orEmpty(),
                mediaType = detail.mediaType,
            ).trim().takeIf { it.startsWith("http", ignoreCase = true) }
        }.getOrNull()
        fallbackUrl?.let { TvMediaTrailer(url = it, userAgent = TRAILER_USER_AGENT) }
    }

    suspend fun resolveTrailerUrl(detail: MediaDetail): String? = resolveTrailer(detail)?.url

    fun shutdown() {
        if (nativeReady) {
            runCatching { VelvetNativeJni.nativeShutdown() }
        }
    }

    /**
     * Picks the best 4K HDR stream (preferring 4K + DV/HDR10+ + healthy seeders).
     */
    fun pickBest4kHdrStream(sources: List<StreamSource>): StreamSource? {
        if (sources.isEmpty()) return null
        return sources.maxWithOrNull(
            compareBy<StreamSource> { it.quality.equals("4K", ignoreCase = true) }
                .thenBy { !it.hdr.isNullOrBlank() }
                .thenBy { it.score }
                .thenBy { it.seeders }
        )
    }

    private fun rewriteLoopbackStreamUrl(rawUrl: String): String {
        val serverHost = lanServerBaseUrl.toHttpUrlOrNull()?.host ?: return rawUrl
        return rawUrl
            .replace("http://127.0.0.1:", "http://$serverHost:")
            .replace("http://localhost:", "http://$serverHost:")
    }

    private inline fun <reified T> lanGet(path: String, query: Map<String, String> = emptyMap()): T {
        val base = "$lanServerBaseUrl$path".toHttpUrlOrNull()
            ?: throw IOException("Invalid LAN URL: $lanServerBaseUrl$path")
        val urlBuilder = base.newBuilder()
        query.forEach { (k, v) -> urlBuilder.addQueryParameter(k, v) }
        val request = Request.Builder().url(urlBuilder.build()).get().build()
        http.newCall(request).execute().use { resp ->
            val body = resp.body?.string().orEmpty()
            if (!resp.isSuccessful) throw IOException("LAN GET $path failed (${resp.code}): $body")
            return json.decodeFromString(body)
        }
    }

    private inline fun <reified Req, reified Res> lanPost(path: String, payload: Req): Res {
        val request = Request.Builder()
            .url("$lanServerBaseUrl$path")
            .post(json.encodeToString(payload).toRequestBody(jsonMediaType))
            .build()
        http.newCall(request).execute().use { resp ->
            val body = resp.body?.string().orEmpty()
            if (!resp.isSuccessful) throw IOException("LAN POST $path failed (${resp.code}): $body")
            return json.decodeFromString(body)
        }
    }

    // -------------------------------------------------------------------------
    // Direct TMDB v3 + Torrentio Fallback (when LAN server & JNI are unavailable)
    // -------------------------------------------------------------------------

    private suspend fun directTmdbHomeFeed(): HomeFeed = coroutineScope {
        val tAll = async { directTmdbList("/trending/all/day", null) }
        val tMov = async { directTmdbList("/trending/movie/week", "movie") }
        val tTv = async { directTmdbList("/trending/tv/week", "tv") }
        val topMov = async { directTmdbList("/movie/top_rated", "movie") }
        val topTv = async { directTmdbList("/tv/top_rated", "tv") }
        val nowPlay = async { directTmdbList("/movie/now_playing", "movie") }

        val trendingAll = tAll.await()
        val trendingMovies = tMov.await()
        val hero = trendingAll.firstOrNull { !it.backdropUrl.isNullOrBlank() && it.overview.isNotBlank() }
            ?: trendingMovies.firstOrNull()

        HomeFeed(
            hero = hero,
            trendingAll = trendingAll,
            trendingMovies = trendingMovies,
            trendingTv = tTv.await(),
            topRatedMovies = topMov.await(),
            topRatedTv = topTv.await(),
            nowPlaying = nowPlay.await(),
        )
    }

    private fun directTmdbList(
        path: String,
        forcedType: String?,
        extraQuery: Map<String, String> = emptyMap(),
    ): List<MediaItem> {
        val raw = tmdbGet<TmdbListResponse>(path, extraQuery)
        return raw.results.mapNotNull { it.toMediaItem(forcedType) }
    }

    private fun directTmdbSearch(query: String, page: Int): List<MediaItem> {
        return directTmdbList(
            path = "/search/multi",
            forcedType = null,
            extraQuery = mapOf("query" to query, "page" to page.coerceAtLeast(1).toString()),
        )
    }

    private fun directTmdbDetail(mediaType: String, id: Long): MediaDetail {
        val path = if (mediaType == "tv") "/tv/$id" else "/movie/$id"
        val raw = tmdbGet<TmdbDetailResponse>(
            path = path,
            extraQuery = mapOf("append_to_response" to "external_ids,credits,recommendations"),
        )
        val release = raw.releaseDate ?: raw.firstAirDate
        return MediaDetail(
            id = raw.id,
            mediaType = mediaType,
            imdbId = raw.imdbId ?: raw.externalIds?.imdbId,
            title = raw.title ?: raw.name ?: "Untitled",
            tagline = raw.tagline?.takeIf { it.isNotBlank() },
            overview = raw.overview.orEmpty(),
            posterUrl = raw.posterPath?.let { "$TMDB_POSTER$it" },
            backdropUrl = raw.backdropPath?.let { "$TMDB_BACKDROP$it" },
            releaseDate = release,
            year = release?.take(4),
            runtime = raw.runtime ?: raw.episodeRunTime.firstOrNull(),
            rating = raw.voteAverage ?: 0.0,
            voteCount = raw.voteCount ?: 0L,
            genres = raw.genres.map { it.name },
            cast = raw.credits?.cast?.take(12)?.map {
                CastMember(
                    id = it.id,
                    name = it.name,
                    character = it.character.orEmpty(),
                    profileUrl = it.profilePath?.let { p -> "$TMDB_PROFILE$p" },
                )
            }.orEmpty(),
            seasons = raw.seasons.filter { it.seasonNumber > 0 }.map {
                SeasonSummary(
                    seasonNumber = it.seasonNumber,
                    name = it.name,
                    episodeCount = it.episodeCount,
                    airDate = it.airDate,
                    posterUrl = it.posterPath?.let { p -> "$TMDB_POSTER$p" },
                )
            },
            recommendations = raw.recommendations?.results?.mapNotNull { it.toMediaItem(mediaType) }.orEmpty(),
        )
    }

    private fun directTmdbSeason(tvId: Long, seasonNumber: Int): List<EpisodeItem> {
        val raw = tmdbGet<TmdbSeasonResponse>("/tv/$tvId/season/$seasonNumber")
        return raw.episodes.map {
            EpisodeItem(
                episodeNumber = it.episodeNumber,
                seasonNumber = it.seasonNumber,
                name = it.name,
                overview = it.overview.orEmpty(),
                stillUrl = it.stillPath?.let { s -> "$TMDB_STILL$s" },
                airDate = it.airDate,
                runtime = it.runtime,
                rating = it.voteAverage ?: 0.0,
            )
        }
    }

    private fun directTmdbLogoUrl(mediaType: String, id: Long): String? {
        val path = "/$mediaType/$id/images"
        val raw = tmdbGet<TmdbImagesResponse>(
            path = path,
            extraQuery = mapOf("include_image_language" to "en,null"),
        )
        return raw.logos
            .filter { entry ->
                val fp = entry.filePath.trim()
                fp.startsWith("/") && fp.lowercase().endsWith(".png")
            }
            .mapNotNull { entry ->
                val iso = entry.iso6391?.trim()?.lowercase()?.takeIf { it.isNotEmpty() && it != "null" }
                val langRank = when (iso) {
                    "en" -> 1
                    null -> 0
                    else -> return@mapNotNull null
                }
                val wide = if (entry.aspectRatio >= 1.0 && entry.width >= 200) 1 else 0
                Triple(langRank * 10 + wide, entry.voteAverage, entry)
            }
            .maxWithOrNull(compareBy({ it.first }, { it.second }, { it.third.voteCount }, { it.third.width }))
            ?.let { "https://image.tmdb.org/t/p/w500${it.third.filePath.trim()}" }
    }

    private fun directTmdbCategory(category: String, page: Int = 1): List<MediaItem> {
        val p = page.coerceIn(1, 25).toString()
        val key = category.trim().lowercase()
        if (key.startsWith("movie:")) {
            val gid = key.removePrefix("movie:")
            return directTmdbList("/discover/movie", "movie", mapOf("with_genres" to gid, "sort_by" to "popularity.desc", "page" to p))
        }
        if (key.startsWith("tv:")) {
            val gid = key.removePrefix("tv:")
            return directTmdbList("/discover/tv", "tv", mapOf("with_genres" to gid, "sort_by" to "popularity.desc", "page" to p))
        }
        if (key.startsWith("anime_genre:")) {
            val gid = key.removePrefix("anime_genre:")
            return directTmdbList("/discover/tv", "tv", mapOf("with_genres" to "16,$gid", "with_original_language" to "ja", "sort_by" to "popularity.desc", "page" to p))
        }
        if (key.startsWith("anime_movie_genre:")) {
            val gid = key.removePrefix("anime_movie_genre:")
            return directTmdbList("/discover/movie", "movie", mapOf("with_genres" to "16,$gid", "with_original_language" to "ja", "sort_by" to "popularity.desc", "page" to p))
        }
        if (key.startsWith("anime_studio:")) {
            val sid = key.removePrefix("anime_studio:")
            return directTmdbList("/discover/tv", "tv", mapOf("with_companies" to sid, "with_genres" to "16", "sort_by" to "popularity.desc", "page" to p))
        }
        return when (key) {
            "trending", "trending_all", "new_popular" -> directTmdbList("/trending/all/day", null, mapOf("page" to p))
            "trending_movies", "movies" -> directTmdbList("/trending/movie/week", "movie", mapOf("page" to p))
            "popular_movies" -> directTmdbList("/movie/popular", "movie", mapOf("page" to p))
            "top_rated_movies" -> directTmdbList("/movie/top_rated", "movie", mapOf("page" to p))
            "now_playing", "latest_releases" -> directTmdbList("/movie/now_playing", "movie", mapOf("page" to p))
            "upcoming_movies" -> directTmdbList("/movie/upcoming", "movie", mapOf("page" to p))
            "trending_tv", "tv" -> directTmdbList("/trending/tv/week", "tv", mapOf("page" to p))
            "popular_tv" -> directTmdbList("/tv/popular", "tv", mapOf("page" to p))
            "top_rated_tv" -> directTmdbList("/tv/top_rated", "tv", mapOf("page" to p))
            "on_the_air_tv" -> directTmdbList("/tv/on_the_air", "tv", mapOf("page" to p))
            "airing_today_tv" -> directTmdbList("/tv/airing_today", "tv", mapOf("page" to p))
            "korean_series", "kdrama" -> directTmdbList("/discover/tv", "tv", mapOf("with_origin_country" to "KR", "sort_by" to "popularity.desc", "page" to p))
            "japanese_series" -> directTmdbList("/discover/tv", "tv", mapOf("with_origin_country" to "JP", "sort_by" to "popularity.desc", "page" to p))
            "asian_series" -> directTmdbList("/discover/tv", "tv", mapOf("with_original_language" to "ko|ja|zh|th", "sort_by" to "popularity.desc", "page" to p))
            "korean_movies" -> directTmdbList("/discover/movie", "movie", mapOf("with_origin_country" to "KR", "sort_by" to "popularity.desc", "page" to p))
            "japanese_movies" -> directTmdbList("/discover/movie", "movie", mapOf("with_origin_country" to "JP", "sort_by" to "popularity.desc", "page" to p))
            "asian_movies" -> directTmdbList("/discover/movie", "movie", mapOf("with_original_language" to "ko|ja|zh|th", "sort_by" to "popularity.desc", "page" to p))
            "scifi_tv" -> directTmdbList("/discover/tv", "tv", mapOf("with_genres" to "10765", "sort_by" to "popularity.desc", "page" to p))
            "action_tv", "adventure_tv" -> directTmdbList("/discover/tv", "tv", mapOf("with_genres" to "10759", "sort_by" to "popularity.desc", "page" to p))
            "fantasy_tv" -> directTmdbList("/discover/tv", "tv", mapOf("with_genres" to "10765", "sort_by" to "popularity.desc", "page" to p))
            "horror_tv" -> directTmdbList("/discover/tv", "tv", mapOf("with_genres" to "9648,27", "sort_by" to "popularity.desc", "page" to p))
            "classics_movies" -> directTmdbList("/discover/movie", "movie", mapOf("primary_release_date.lte" to "2000-12-31", "sort_by" to "vote_count.desc", "page" to p))
            "international_movies" -> directTmdbList("/discover/movie", "movie", mapOf("without_original_language" to "en", "sort_by" to "popularity.desc", "page" to p))
            "medieval_fantasy_movies" -> directTmdbList("/discover/movie", "movie", mapOf("with_genres" to "14,12", "sort_by" to "popularity.desc", "page" to p))
            "medieval_fantasy_tv" -> directTmdbList("/discover/tv", "tv", mapOf("with_genres" to "10765,10759", "sort_by" to "popularity.desc", "page" to p))
            "miniseries_tv" -> directTmdbList("/discover/tv", "tv", mapOf("with_type" to "2", "sort_by" to "popularity.desc", "page" to p))
            "anime", "airing_now_anime", "anime_popular" -> directTmdbList("/discover/tv", "tv", mapOf("with_genres" to "16", "with_original_language" to "ja", "sort_by" to "popularity.desc", "page" to p))
            "anime_popular_movies" -> directTmdbList("/discover/movie", "movie", mapOf("with_genres" to "16", "with_original_language" to "ja", "sort_by" to "popularity.desc", "page" to p))
            "anime_top_rated" -> directTmdbList("/discover/tv", "tv", mapOf("with_genres" to "16", "with_original_language" to "ja", "sort_by" to "vote_average.desc", "vote_count.gte" to "150", "page" to p))
            "anime_top_rated_movies" -> directTmdbList("/discover/movie", "movie", mapOf("with_genres" to "16", "with_original_language" to "ja", "sort_by" to "vote_average.desc", "vote_count.gte" to "150", "page" to p))
            "anime_latest" -> directTmdbList("/discover/tv", "tv", mapOf("with_genres" to "16", "with_original_language" to "ja", "sort_by" to "first_air_date.desc", "vote_count.gte" to "5", "page" to p))
            "anime_latest_movies" -> directTmdbList("/discover/movie", "movie", mapOf("with_genres" to "16", "with_original_language" to "ja", "sort_by" to "primary_release_date.desc", "vote_count.gte" to "5", "page" to p))
            else -> directTmdbList("/trending/all/week", null, mapOf("page" to p))
        }
    }

    private fun directTmdbAnime(kind: String, season: String, year: Int?): List<MediaItem> {
        val isMovie = kind == "movies"
        val path = if (isMovie) "/discover/movie" else "/discover/tv"
        val dateStartKey = if (isMovie) "primary_release_date.gte" else "first_air_date.gte"
        val dateEndKey = if (isMovie) "primary_release_date.lte" else "first_air_date.lte"
        val query = buildMap {
            put("with_genres", "16")
            put("with_origin_country", "JP")
            put("sort_by", "popularity.desc")
            if (year != null) {
                val (start, end) = when (season) {
                    "winter" -> "$year-01-01" to "$year-03-31"
                    "spring" -> "$year-04-01" to "$year-06-30"
                    "summer" -> "$year-07-01" to "$year-09-30"
                    "fall" -> "$year-10-01" to "$year-12-31"
                    else -> "$year-01-01" to "$year-12-31"
                }
                put(dateStartKey, start)
                put(dateEndKey, end)
            }
        }
        return directTmdbList(path, if (isMovie) "movie" else "tv", query)
    }

    private suspend fun directTmdbDiscover(genreId: Int?, region: String): List<MediaItem> = coroutineScope {
        val query = buildMap {
            put("sort_by", "popularity.desc")
            if (genreId != null) put("with_genres", genreId.toString())
            when (region) {
                "", "all" -> Unit
                "korean", "kr" -> put("with_origin_country", "KR")
                "japanese", "jp" -> put("with_origin_country", "JP")
                "asian" -> put("with_original_language", "ko|ja|zh|th")
                else -> if (region.length == 2) put("with_origin_country", region.uppercase())
            }
        }
        val movies = async { runCatching { directTmdbList("/discover/movie", "movie", query) }.getOrDefault(emptyList()) }
        val tv = async { runCatching { directTmdbList("/discover/tv", "tv", query) }.getOrDefault(emptyList()) }
        val mList = movies.await()
        val tList = tv.await()
        val merged = mutableListOf<MediaItem>()
        val maxLen = maxOf(mList.size, tList.size)
        for (i in 0 until maxLen) {
            if (i < mList.size) merged.add(mList[i])
            if (i < tList.size) merged.add(tList[i])
        }
        merged
    }

    private fun directTorrentioStreams(
        mediaType: String,
        imdbId: String,
        season: Int?,
        episode: Int?,
    ): List<StreamSource> {
        val (stremioType, stremioId) = if (mediaType == "tv") {
            "series" to "$imdbId:${season ?: 1}:${episode ?: 1}"
        } else {
            "movie" to imdbId
        }
        val url = "$TORRENTIO_BASE/stream/$stremioType/$stremioId.json"
        val request = Request.Builder()
            .url(url)
            .header("User-Agent", "Mozilla/5.0 (Android TV) VelvetTV/0.1.0")
            .get()
            .build()

        http.newCall(request).execute().use { resp ->
            val body = resp.body?.string().orEmpty()
            if (!resp.isSuccessful) throw IOException("Torrentio HTTP ${resp.code}")
            val payload = json.decodeFromString<TorrentioResponse>(body)
            return payload.streams
                .mapNotNull { parseTorrentioStream(it) }
                .sortedWith(compareByDescending<StreamSource> { it.score }.thenByDescending { it.seeders })
                .take(24)
        }
    }

    private fun parseTorrentioStream(raw: TorrentioRawStream): StreamSource? {
        val hash = raw.infoHash?.trim()?.lowercase() ?: return null
        if (hash.length != 40) return null

        val name = raw.name.orEmpty()
        val title = raw.title.orEmpty()
        val combined = "$name $title"
        val lower = combined.lowercase()

        val quality = when {
            lower.contains("2160p") || lower.contains("4k") || lower.contains("uhd") -> "4K"
            lower.contains("1080p") -> "1080p"
            lower.contains("720p") -> "720p"
            else -> "SD"
        }
        val hasDv = lower.contains("dolby vision") || Regex("\\bdv\\b|\\bdovi\\b").containsMatchIn(lower)
        val hasHdr10Plus = lower.contains("hdr10+")
        val hasHdr = lower.contains("hdr")
        val hdr = when {
            hasDv && hasHdr -> "DV + HDR"
            hasDv -> "DV"
            hasHdr10Plus -> "HDR10+"
            hasHdr -> "HDR"
            else -> null
        }
        val codec = when {
            lower.contains("hevc") || lower.contains("x265") || lower.contains("h265") || lower.contains("h.265") -> "HEVC"
            lower.contains("av1") -> "AV1"
            lower.contains("x264") || lower.contains("h264") || lower.contains("h.264") || lower.contains("avc") -> "H.264"
            else -> null
        }
        val audio = when {
            lower.contains("atmos") -> "Atmos"
            lower.contains("truehd") -> "TrueHD"
            lower.contains("dts") -> "DTS"
            lower.contains("ddp") || lower.contains("dd+") || lower.contains("eac3") -> "DDP 5.1"
            lower.contains("aac") -> "AAC"
            else -> null
        }

        val seeders = Regex("👤\\s*(\\d+)").find(title)?.groupValues?.getOrNull(1)?.toIntOrNull() ?: 0
        val sizeLabel = Regex("💾\\s*([\\d.]+\\s*[GMKT]B)", RegexOption.IGNORE_CASE)
            .find(title)?.groupValues?.getOrNull(1)
        val provider = name.lineSequence().firstOrNull()?.trim()?.ifBlank { "Torrentio" } ?: "Torrentio"
        val cleanTitle = title.lineSequence().firstOrNull()?.trim()?.ifBlank { provider } ?: provider

        val qualityScore = when (quality) {
            "4K" -> 500L
            "1080p" -> 300L
            "720p" -> 150L
            else -> 50L
        }
        val hdrScore = when (hdr) {
            "DV + HDR" -> 160L
            "DV", "HDR10+" -> 130L
            "HDR" -> 100L
            else -> 0L
        }
        val audioScore = when (audio) {
            "Atmos", "TrueHD" -> 60L
            "DTS", "DDP 5.1" -> 35L
            else -> 10L
        }
        val seederScore = seeders.coerceAtMost(250).toLong() * 2L

        return StreamSource(
            id = "${hash}_${raw.fileIdx ?: 0}",
            infoHash = hash,
            fileIdx = raw.fileIdx,
            title = cleanTitle,
            provider = provider,
            quality = quality,
            hdr = hdr,
            codec = codec,
            audio = audio,
            sizeLabel = sizeLabel,
            sizeBytes = null,
            seeders = seeders,
            filename = raw.behaviorHints?.filename,
            score = qualityScore + hdrScore + audioScore + seederScore,
            isBrowserFriendly = codec == "H.264" && hdr == null,
            trackers = raw.sources.filter { it.startsWith("tracker:") }.map { it.removePrefix("tracker:") },
        )
    }

    private inline fun <reified T> tmdbGet(path: String, extraQuery: Map<String, String> = emptyMap()): T {
        val base = "$TMDB_BASE$path".toHttpUrlOrNull()
            ?: throw IOException("Invalid TMDB URL: $TMDB_BASE$path")
        val urlBuilder = base.newBuilder()
            .addQueryParameter("api_key", tmdbApiKey)
            .addQueryParameter("language", "en-US")
        extraQuery.forEach { (k, v) -> urlBuilder.addQueryParameter(k, v) }

        val request = Request.Builder()
            .url(urlBuilder.build())
            .header("User-Agent", "VelvetTV/0.1.0")
            .get()
            .build()

        http.newCall(request).execute().use { resp ->
            val body = resp.body?.string().orEmpty()
            if (!resp.isSuccessful) throw IOException("TMDB $path HTTP ${resp.code}: $body")
            return json.decodeFromString(body)
        }
    }

    companion object {
        private const val TAG = "VelvetCoreBridge"
        const val TRAILER_USER_AGENT =
            "Mozilla/5.0 (Macintosh; Intel Mac OS X 15_7_3) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.0 Safari/605.1.15"
        private const val TMDB_BASE = "https://api.themoviedb.org/3"
        private const val TMDB_POSTER = "https://image.tmdb.org/t/p/w500"
        private const val TMDB_BACKDROP = "https://image.tmdb.org/t/p/original"
        private const val TMDB_PROFILE = "https://image.tmdb.org/t/p/w185"
        private const val TMDB_STILL = "https://image.tmdb.org/t/p/w500"
        private const val TORRENTIO_BASE = "https://torrentio.strem.fun/sort=seeders|qualityfilter=scr,cam,3d"
    }
}

// -------------------------------------------------------------------------
// Internal TMDB & Torrentio wire DTOs
// -------------------------------------------------------------------------

@Serializable
private data class TmdbListResponse(
    val results: List<TmdbRawItem> = emptyList(),
)

@Serializable
private data class TmdbRawItem(
    val id: Long,
    @SerialName("media_type") val mediaType: String? = null,
    val title: String? = null,
    val name: String? = null,
    val overview: String? = null,
    @SerialName("poster_path") val posterPath: String? = null,
    @SerialName("backdrop_path") val backdropPath: String? = null,
    @SerialName("release_date") val releaseDate: String? = null,
    @SerialName("first_air_date") val firstAirDate: String? = null,
    @SerialName("vote_average") val voteAverage: Double? = null,
    @SerialName("vote_count") val voteCount: Long? = null,
    @SerialName("genre_ids") val genreIds: List<Long> = emptyList(),
) {
    fun toMediaItem(forcedType: String?): MediaItem? {
        val resolvedType = forcedType ?: mediaType ?: if (title != null) "movie" else "tv"
        if (resolvedType != "movie" && resolvedType != "tv") return null
        val displayTitle = title ?: name ?: return null
        val date = releaseDate ?: firstAirDate
        return MediaItem(
            id = id,
            mediaType = resolvedType,
            title = displayTitle,
            overview = overview.orEmpty(),
            posterUrl = posterPath?.let { "https://image.tmdb.org/t/p/w500$it" },
            backdropUrl = backdropPath?.let { "https://image.tmdb.org/t/p/original$it" },
            releaseDate = date,
            year = date?.take(4),
            rating = voteAverage ?: 0.0,
            voteCount = voteCount ?: 0L,
            genreIds = genreIds,
        )
    }
}

@Serializable
private data class TmdbDetailResponse(
    val id: Long,
    @SerialName("imdb_id") val imdbId: String? = null,
    @SerialName("external_ids") val externalIds: TmdbExternalIds? = null,
    val title: String? = null,
    val name: String? = null,
    val tagline: String? = null,
    val overview: String? = null,
    @SerialName("poster_path") val posterPath: String? = null,
    @SerialName("backdrop_path") val backdropPath: String? = null,
    @SerialName("release_date") val releaseDate: String? = null,
    @SerialName("first_air_date") val firstAirDate: String? = null,
    val runtime: Int? = null,
    @SerialName("episode_run_time") val episodeRunTime: List<Int> = emptyList(),
    @SerialName("vote_average") val voteAverage: Double? = null,
    @SerialName("vote_count") val voteCount: Long? = null,
    val genres: List<TmdbGenre> = emptyList(),
    val credits: TmdbCredits? = null,
    val seasons: List<TmdbSeasonSummary> = emptyList(),
    val recommendations: TmdbListResponse? = null,
)

@Serializable
private data class TmdbExternalIds(@SerialName("imdb_id") val imdbId: String? = null)

@Serializable
private data class TmdbGenre(val name: String)

@Serializable
private data class TmdbCredits(val cast: List<TmdbCast> = emptyList())

@Serializable
private data class TmdbCast(
    val id: Long,
    val name: String,
    val character: String? = null,
    @SerialName("profile_path") val profilePath: String? = null,
)

@Serializable
private data class TmdbSeasonSummary(
    @SerialName("season_number") val seasonNumber: Int,
    val name: String,
    @SerialName("episode_count") val episodeCount: Int = 0,
    @SerialName("air_date") val airDate: String? = null,
    @SerialName("poster_path") val posterPath: String? = null,
)

@Serializable
private data class TmdbSeasonResponse(val episodes: List<TmdbEpisode> = emptyList())

@Serializable
private data class TmdbEpisode(
    @SerialName("episode_number") val episodeNumber: Int,
    @SerialName("season_number") val seasonNumber: Int,
    val name: String,
    val overview: String? = null,
    @SerialName("still_path") val stillPath: String? = null,
    @SerialName("air_date") val airDate: String? = null,
    val runtime: Int? = null,
    @SerialName("vote_average") val voteAverage: Double? = null,
)

@Serializable
private data class TorrentioResponse(val streams: List<TorrentioRawStream> = emptyList())

@Serializable
private data class TorrentioRawStream(
    val name: String? = null,
    val title: String? = null,
    val infoHash: String? = null,
    val fileIdx: Int? = null,
    val sources: List<String> = emptyList(),
    val behaviorHints: TorrentioBehaviorHints? = null,
)

@Serializable
private data class TorrentioBehaviorHints(val filename: String? = null)

@Serializable
private data class NativeStartStreamPayload(
    val infoHash: String,
    val fileIdx: Int? = null,
    val trackers: List<String> = emptyList(),
    val filename: String? = null,
    val isDebridCached: Boolean = false,
)

@Serializable
private data class NativeTrailerInfoDto(
    val url: String = "",
    val userAgent: String = "",
    val isHls: Boolean = false,
)

@Serializable
private data class TmdbImagesResponse(
    val logos: List<TmdbLogoEntry> = emptyList(),
)

@Serializable
private data class TmdbLogoEntry(
    @SerialName("file_path") val filePath: String = "",
    @SerialName("iso_639_1") val iso6391: String? = null,
    @SerialName("vote_average") val voteAverage: Double = 0.0,
    @SerialName("vote_count") val voteCount: Long = 0L,
    val width: Int = 0,
    @SerialName("aspect_ratio") val aspectRatio: Double = 0.0,
)

@Serializable
private data class HarborSettingsPatch(
    val useCdnFirst: Boolean,
    val httpStreamsEnabled: Boolean,
    val excludeCamTs: Boolean,
    val maxStreamGb: Int,
    val preferHdr: Boolean,
    val preferCodec: String,
    val prefer4kDebridOverHttp: Boolean,
    val httpAutoSortByLatency: Boolean,
    val audioLang: String,
    val httpBackends: List<HttpBackendItem> = emptyList(),
    val debridProvider: String = "none",
    val debridApiKey: String = "",
    val p2pPort: Int = 0,
    val p2pMaxConcurrent: Int = 4,
    val p2pPeerLimit: Int = 64,
    val theintrodbApiKey: String = "",
    val countryAutoDetect: Boolean = true,
    val countryOverride: String = "",
    val tmdbApiKey: String = "",
    val cacheTtlHours: Int = 24,
    val deleteAfterWatch: Boolean = false,
    val subtitleSourcePriority: String = "embedded_first",
    val autoCapQualityToScreen: Boolean = true,
    val playBehavior: String = "auto_best",
    val lowStorageMode: Boolean = false,
    val cacheLimitMb: Int = 1024,
)
