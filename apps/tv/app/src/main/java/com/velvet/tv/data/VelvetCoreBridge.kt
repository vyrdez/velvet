package com.velvet.tv.data

import android.content.Context
import android.util.Log
import com.velvet.tv.BuildConfig
import com.velvet.tv.model.ActiveStreamInfo
import com.velvet.tv.model.CastMember
import com.velvet.tv.model.EpisodeItem
import com.velvet.tv.model.ExternalSubtitleItem
import com.velvet.tv.model.HomeFeed
import com.velvet.tv.model.HttpBackendItem
import com.velvet.tv.model.MediaDetail
import com.velvet.tv.model.MediaItem
import com.velvet.tv.model.SeasonSummary
import com.velvet.tv.model.StartStreamRequest
import com.velvet.tv.model.StreamSource
import com.velvet.tv.model.TvMediaTrailer
import com.velvet.tv.model.TvSettings
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.async
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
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
import java.io.File
import java.io.IOException
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicInteger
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
    external fun nativeResolveStreamsWithHint(
        mediaType: String,
        imdbId: String,
        season: Int,
        episode: Int,
        title: String,
        year: String,
        tmdbId: Long,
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
    external fun nativeFetchExternalSubtitles(
        mediaType: String,
        imdbId: String,
        tmdbId: Long,
        title: String,
        season: Int,
        episode: Int,
        releaseHint: String,
    ): String
    external fun nativeDownloadSubtitleToCache(url: String, cacheKey: String): String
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
    private val bridgeScope = CoroutineScope(Dispatchers.IO + SupervisorJob())
    private val logoCacheFile = File(appContext.cacheDir, LOGO_CACHE_FILE)
    private val logoCache = ConcurrentHashMap<String, LogoDiskEntry>()
    private val logoInFlight = ConcurrentHashMap<String, CompletableDeferred<String?>>()
    private val externalSubsCache = ConcurrentHashMap<String, List<ExternalSubtitleItem>>()
    private val resolveInFlight = ConcurrentHashMap<String, CompletableDeferred<List<StreamSource>>>()
    private val logoDirtyCount = AtomicInteger(0)
    private val logoFlushScheduled = AtomicBoolean(false)
    private val logoDiskLock = Any()
    private val sessionSeed: Long = System.nanoTime()

    @Volatile
    private var activeAppLang: String = "en"

    @Volatile
    private var activePreferCdn: Boolean = true

    private val preloadLock = Any()
    private var currentPreload: PreloadState? = null

    var activeMode: BridgeMode = BridgeMode.LAN_SERVER
        private set

    init {
        loadLogoCacheFromDisk()
        val initialSettings = runCatching { TvPreferences(appContext).getSettings() }.getOrNull()
        if (initialSettings != null) {
            activeAppLang = normalizeLang(initialSettings.appLanguage)
            activePreferCdn = initialSettings.useCdnFirst
        }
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
                var settings = initialSettings ?: prefs.getSettings()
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

    suspend fun fetchExternalSubtitles(
        mediaType: String,
        imdbId: String,
        tmdbId: Long,
        title: String,
        season: Int? = null,
        episode: Int? = null,
        releaseHint: String? = null,
    ): List<ExternalSubtitleItem> = withContext(Dispatchers.IO) {
        val mt = if (mediaType.equals("tv", ignoreCase = true) || mediaType.equals("series", ignoreCase = true)) "tv" else "movie"
        val cleanImdb = imdbId.trim()
        val s = season?.takeIf { it > 0 } ?: 0
        val e = episode?.takeIf { it > 0 } ?: 0
        val hint = releaseHint.orEmpty().trim()
        val cacheKey = "$mt|$cleanImdb|$s|$e|$hint"
        externalSubsCache[cacheKey]?.let { return@withContext it }

        val items = if (nativeReady) {
            val nativeItems = runCatching {
                val raw = VelvetNativeJni.nativeFetchExternalSubtitles(mt, cleanImdb, tmdbId, title, s, e, hint)
                json.decodeFromString<List<ExternalSubtitleItem>>(raw)
            }.onFailure { err ->
                Log.w(TAG, "nativeFetchExternalSubtitles failed: ${err.message}; trying OkHttp OpenSubtitles v3")
            }.getOrDefault(emptyList())

            if (nativeItems.isNotEmpty()) {
                nativeItems
            } else {
                val fallback = directFetchOpenSubtitlesV3(mt, cleanImdb, s.takeIf { it > 0 }, e.takeIf { it > 0 })
                Log.i(TAG, "fetchExternalSubtitles OkHttp fallback key=$cacheKey count=${fallback.size}")
                fallback
            }
        } else {
            val fallback = directFetchOpenSubtitlesV3(mt, cleanImdb, s.takeIf { it > 0 }, e.takeIf { it > 0 })
            Log.i(TAG, "fetchExternalSubtitles OkHttp direct key=$cacheKey count=${fallback.size}")
            fallback
        }

        if (items.isNotEmpty()) {
            externalSubsCache[cacheKey] = items
        }
        items
    }

    suspend fun downloadSubtitleToCache(url: String, cacheKey: String): String? = withContext(Dispatchers.IO) {
        val cleanUrl = url.trim()
        if (cleanUrl.isEmpty()) return@withContext null
        if (nativeReady) {
            val nativePath = runCatching {
                VelvetNativeJni.nativeDownloadSubtitleToCache(cleanUrl, cacheKey).takeIf { it.isNotBlank() }
            }.onFailure { err ->
                Log.w(TAG, "nativeDownloadSubtitleToCache failed for $cacheKey: ${err.message}; trying OkHttp fallback")
            }.getOrNull()
            if (nativePath != null) return@withContext nativePath
        }
        runCatching {
            val req = Request.Builder().url(cleanUrl).get().build()
            http.newCall(req).execute().use { resp ->
                if (!resp.isSuccessful) {
                    Log.w(TAG, "Direct subtitle download HTTP ${resp.code} for $cacheKey")
                    return@use null
                }
                val body = resp.body?.string()?.trimStart('\uFEFF') ?: return@use null
                val subsDir = appContext.cacheDir.resolve("velvet-cache/subs").apply { mkdirs() }
                val safe = sanitizeSubCacheKey(cacheKey)
                val ext = if (body.trimStart().startsWith("WEBVTT")) "vtt" else "srt"
                val target = File(subsDir, "$safe.$ext")
                val tmp = File(subsDir, "$safe.$ext.tmp.${System.nanoTime()}")
                tmp.writeText(body, Charsets.UTF_8)
                if (!tmp.renameTo(target)) {
                    target.delete()
                    tmp.renameTo(target)
                }
                Log.i(TAG, "Direct subtitle cached path=${target.absolutePath} bytes=${body.length}")
                target.absolutePath
            }
        }.onFailure { err ->
            Log.w(TAG, "Direct subtitle download failed for $cacheKey: ${err.message}")
        }.getOrNull()
    }

    private fun sanitizeSubCacheKey(raw: String): String {
        val out = buildString {
            var prevUnderscore = false
            for (ch in raw.trim()) {
                if (ch.isLetterOrDigit() && ch.code < 128 || ch == '-') {
                    append(ch)
                    prevUnderscore = false
                } else if (!prevUnderscore && isNotEmpty()) {
                    append('_')
                    prevUnderscore = true
                }
                if (length >= 80) break
            }
        }.trimEnd('_')
        return out.ifEmpty { "sub" }
    }

    private fun directFetchOpenSubtitlesV3(
        mediaType: String,
        imdbId: String,
        season: Int?,
        episode: Int?,
    ): List<ExternalSubtitleItem> {
        if (imdbId.isBlank()) return emptyList()
        val baseId = if (mediaType == "tv") {
            if (season != null && episode != null) "series/$imdbId:$season:$episode" else "series/$imdbId"
        } else {
            "movie/$imdbId"
        }
        val url = "https://opensubtitles-v3.strem.io/subtitles/$baseId.json"
        return runCatching {
            val req = Request.Builder().url(url).get().build()
            http.newCall(req).execute().use { resp ->
                if (!resp.isSuccessful) {
                    Log.w(TAG, "directFetchOpenSubtitlesV3 HTTP ${resp.code} url=$url")
                    return@use emptyList()
                }
                val text = resp.body?.string() ?: return@use emptyList()
                val parsed = json.decodeFromString<OpenSubtitlesV3Response>(text)
                parsed.subtitles.mapIndexedNotNull { idx, sub ->
                    val subUrl = sub.url.trim()
                    if (subUrl.isEmpty()) return@mapIndexedNotNull null
                    val rawLang = sub.lang.trim().lowercase().substringBefore('-').substringBefore('_')
                    if (rawLang.isEmpty()) return@mapIndexedNotNull null
                    val (code, name) = normalizeFallbackSubLang(rawLang)
                    val meta = "${sub.subtitleFileName.orEmpty()} ${sub.movieReleaseName.orEmpty()} $subUrl".lowercase()
                    val isSdh = meta.contains("sdh") || meta.contains("hearing") || meta.contains(".hi.")
                    val format = when {
                        subUrl.substringBefore('?').endsWith(".vtt", ignoreCase = true) -> "vtt"
                        subUrl.substringBefore('?').endsWith(".ass", ignoreCase = true) -> "ass"
                        else -> "srt"
                    }
                    ExternalSubtitleItem(
                        id = if (sub.id.isNotBlank()) "osv3_${sub.id}" else "osv3_${code}_$idx",
                        langCode = code,
                        langName = name,
                        displayName = name,
                        url = subUrl,
                        provider = "opensubtitles-v3",
                        isSdh = isSdh,
                        isSynced = false,
                        score = (520 - idx.coerceAtMost(20) - if (isSdh) 25 else 0),
                        releaseName = sub.movieReleaseName ?: sub.subtitleFileName,
                        format = format,
                    )
                }.sortedByDescending { it.score }
            }
        }.onFailure { err ->
            Log.w(TAG, "directFetchOpenSubtitlesV3 error url=$url: ${err.message}")
        }.getOrDefault(emptyList())
    }

    private fun normalizeFallbackSubLang(raw: String): Pair<String, String> = when (raw) {
        "en", "eng", "english" -> "en" to "English"
        "id", "ind", "in", "indonesian" -> "id" to "Indonesian"
        "es", "spa", "spanish" -> "es" to "Spanish"
        "fr", "fra", "fre", "french" -> "fr" to "French"
        "de", "deu", "ger", "german" -> "de" to "German"
        "it", "ita", "italian" -> "it" to "Italian"
        "pt", "por", "pob", "pb", "portuguese" -> "pt" to "Portuguese"
        "ja", "jpn", "japanese" -> "ja" to "Japanese"
        "ko", "kor", "korean" -> "ko" to "Korean"
        "zh", "zho", "chi", "cmn", "chinese" -> "zh" to "Chinese"
        "ru", "rus", "russian" -> "ru" to "Russian"
        "ar", "ara", "arabic" -> "ar" to "Arabic"
        "hi", "hin", "hindi" -> "hi" to "Hindi"
        "nl", "nld", "dut", "dutch" -> "nl" to "Dutch"
        "tr", "tur", "turkish" -> "tr" to "Turkish"
        "pl", "pol", "polish" -> "pl" to "Polish"
        "sv", "swe", "swedish" -> "sv" to "Swedish"
        "vi", "vie", "vietnamese" -> "vi" to "Vietnamese"
        "th", "tha", "thai" -> "th" to "Thai"
        "ms", "msa", "may", "malay" -> "ms" to "Malay"
        else -> raw.take(2) to raw.replaceFirstChar { it.uppercaseChar() }
    }

    suspend fun resolveStreams(
        mediaType: String,
        imdbId: String,
        season: Int? = null,
        episode: Int? = null,
        title: String = "",
        year: String = "",
        tmdbId: Long = 0L,
    ): List<StreamSource> = withContext(Dispatchers.IO) {
        val coalesceKey = "${mediaType.lowercase()}|${imdbId.trim()}|${season ?: -1}|${episode ?: -1}|$tmdbId"
        val created = CompletableDeferred<List<StreamSource>>()
        val existing = resolveInFlight.putIfAbsent(coalesceKey, created)
        if (existing != null) {
            return@withContext existing.await()
        }
        try {
            val resolved = if (nativeReady) {
                json.decodeFromString<List<StreamSource>>(
                    VelvetNativeJni.nativeResolveStreamsWithHint(
                        mediaType = mediaType,
                        imdbId = imdbId,
                        season = season ?: -1,
                        episode = episode ?: -1,
                        title = title,
                        year = year,
                        tmdbId = tmdbId,
                    )
                )
            } else {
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
            created.complete(resolved)
            resolved
        } catch (t: Throwable) {
            created.completeExceptionally(t)
            throw t
        } finally {
            resolveInFlight.remove(coalesceKey, created)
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

    private fun normalizeLang(raw: String): String {
        val base = raw.trim().substringBefore('-').substringBefore('_').lowercase()
        return if (base.length == 2 && base.all { it.isLetter() }) base else "en"
    }

    private fun tmdbLanguageTag(appLang: String): String = when (normalizeLang(appLang)) {
        "es" -> "es-ES"
        "fr" -> "fr-FR"
        "id" -> "id-ID"
        "ko" -> "ko-KR"
        "ja" -> "ja-JP"
        "zh" -> "zh-CN"
        else -> "en-US"
    }

    private fun loadLogoCacheFromDisk() {
        runCatching {
            if (!logoCacheFile.exists()) return
            val raw = logoCacheFile.readText()
            if (raw.isBlank()) return
            val entries = json.decodeFromString<Map<String, LogoDiskEntry>>(raw)
            val now = System.currentTimeMillis()
            entries.forEach { (k, v) ->
                val validValue = v.value == LOGO_NONE_SENTINEL || v.value.startsWith("http", ignoreCase = true)
                if (validValue && now - v.ts < LOGO_CACHE_TTL_MS) {
                    logoCache[k] = v
                }
            }
        }
    }

    private fun putLogoCache(cacheKey: String, value: String) {
        if (value != LOGO_NONE_SENTINEL && !value.startsWith("http", ignoreCase = true)) return
        logoCache[cacheKey] = LogoDiskEntry(value = value, ts = System.currentTimeMillis())
        val dirty = logoDirtyCount.incrementAndGet()
        if (dirty >= 10 || logoFlushScheduled.compareAndSet(false, true)) {
            bridgeScope.launch {
                if (dirty < 10) delay(2000L)
                flushLogoCacheToDisk()
            }
        }
    }

    private fun flushLogoCacheToDisk() {
        logoFlushScheduled.set(false)
        if (logoDirtyCount.getAndSet(0) == 0) return
        synchronized(logoDiskLock) {
            runCatching {
                val now = System.currentTimeMillis()
                val snapshot = logoCache.entries
                    .filter { now - it.value.ts < LOGO_CACHE_TTL_MS }
                    .associate { it.key to it.value }
                val tmp = File(logoCacheFile.parentFile, "${logoCacheFile.name}.tmp")
                tmp.writeText(json.encodeToString(snapshot))
                if (!tmp.renameTo(logoCacheFile)) {
                    logoCacheFile.writeText(json.encodeToString(snapshot))
                    tmp.delete()
                }
            }
        }
    }

    suspend fun getMediaLogoUrl(mediaType: String, id: Long): String? = withContext(Dispatchers.IO) {
        if (id <= 0L) return@withContext null
        val mt = if (mediaType.trim().lowercase().let { it == "tv" || it == "series" }) "tv" else "movie"
        val lang = normalizeLang(activeAppLang)
        val cacheKey = "$mt:$id:$lang"
        val now = System.currentTimeMillis()
        logoCache[cacheKey]?.let { entry ->
            if (now - entry.ts < LOGO_CACHE_TTL_MS) {
                return@withContext entry.value.takeUnless { it == LOGO_NONE_SENTINEL }
            }
            logoCache.remove(cacheKey)
        }

        // In-flight request deduplication so concurrent card renders share one lookup.
        val newDeferred = CompletableDeferred<String?>()
        val existing = logoInFlight.putIfAbsent(cacheKey, newDeferred)
        if (existing != null) {
            return@withContext existing.await()
        }

        var result: String? = null
        try {
            if (nativeReady) {
                val raw = runCatching { VelvetNativeJni.nativeGetMediaLogoUrl(mt, id).trim() }.getOrDefault("")
                when {
                    raw == LOGO_NONE_SENTINEL -> {
                        putLogoCache(cacheKey, LOGO_NONE_SENTINEL)
                        result = null
                    }
                    raw.startsWith("http", ignoreCase = true) -> {
                        putLogoCache(cacheKey, raw)
                        result = raw
                    }
                    else -> {
                        // Transient failure/429/timeout: NEVER negative-cache!
                        result = null
                    }
                }
            } else if (tmdbApiKey.isNotBlank()) {
                when (val outcome = directTmdbLogoUrlResult(mt, id, lang)) {
                    is LogoFetchResult.Found -> {
                        putLogoCache(cacheKey, outcome.url)
                        result = outcome.url
                    }
                    LogoFetchResult.NoneConfirmed -> {
                        putLogoCache(cacheKey, LOGO_NONE_SENTINEL)
                        result = null
                    }
                    LogoFetchResult.TransientError -> {
                        result = null
                    }
                }
            }
            newDeferred.complete(result)
            result
        } catch (err: Throwable) {
            newDeferred.complete(null)
            null
        } finally {
            logoInFlight.remove(cacheKey, newDeferred)
        }
    }

    // --- Single-slot cancellable background stream preloader ---

    fun makePreloadKey(
        mediaType: String,
        id: Long,
        season: Int? = null,
        episode: Int? = null,
    ): String {
        val mt = if (mediaType.trim().lowercase().let { it == "tv" || it == "series" }) "tv" else "movie"
        return "$mt:$id:${season ?: 0}:${episode ?: 0}"
    }

    fun preloadMedia(
        mediaType: String,
        id: Long,
        imdbId: String? = null,
        title: String = "",
        year: String = "",
        season: Int? = null,
        episode: Int? = null,
        preferCdn: Boolean? = null,
    ) {
        if (id <= 0L) return
        val key = makePreloadKey(mediaType, id, season, episode)
        val useCdn = preferCdn ?: activePreferCdn
        val mt = if (mediaType.trim().lowercase().let { it == "tv" || it == "series" }) "tv" else "movie"

        val staleHashToStop: String?
        val jobToCancel: Job?
        synchronized(preloadLock) {
            val prev = currentPreload
            if (prev != null && prev.key == key && !prev.consumed) {
                val fresh = System.currentTimeMillis() - prev.timestampMs < PRELOAD_TTL_MS
                if (fresh && (prev.job?.isActive == true || prev.activeStream != null || prev.sources != null)) {
                    return
                }
            }
            jobToCancel = prev?.job
            staleHashToStop = prev?.takeIf { !it.consumed }?.activeStream?.infoHash
                ?.takeIf { h -> h.length == 40 && prev.topSource?.isHttpCdn != true }
            currentPreload = PreloadState(
                key = key,
                job = null,
                sources = null,
                topSource = null,
                activeStream = null,
                consumed = false,
                timestampMs = System.currentTimeMillis(),
            )
        }
        jobToCancel?.cancel()
        if (staleHashToStop != null) {
            bridgeScope.launch { stopStream(staleHashToStop) }
        }

        val job = bridgeScope.launch {
            runCatching {
                val resolvedDetail = if (imdbId.isNullOrBlank() || title.isBlank() || year.isBlank()) {
                    runCatching { getMediaDetail(mt, id) }.getOrNull()
                } else {
                    null
                }
                val resolvedImdb = imdbId?.trim()?.takeIf { it.isNotEmpty() }
                    ?: resolvedDetail?.imdbId?.trim()?.takeIf { it.isNotEmpty() }
                    ?: return@runCatching
                val resolvedTitle = title.trim().ifEmpty { resolvedDetail?.title.orEmpty() }
                val resolvedYear = year.trim().ifEmpty { resolvedDetail?.year.orEmpty() }
                val sources = resolveStreams(
                    mediaType = mt,
                    imdbId = resolvedImdb,
                    season = season,
                    episode = episode,
                    title = resolvedTitle,
                    year = resolvedYear,
                    tmdbId = id,
                )
                if (sources.isEmpty()) return@runCatching

                val top = if (useCdn) {
                    sources.firstOrNull { it.isHttpCdn && !it.directUrl.isNullOrBlank() }
                        ?: sources.firstOrNull { it.isDebridCached }
                        ?: sources.first()
                } else {
                    sources.firstOrNull { !it.isHttpCdn } ?: sources.first()
                }

                synchronized(preloadLock) {
                    val cur = currentPreload ?: return@runCatching
                    if (cur.key != key || cur.consumed) return@runCatching
                    cur.sources = sources
                    cur.topSource = top
                    cur.timestampMs = System.currentTimeMillis()
                }

                Log.i(TAG, "preloadMedia resolved key=$key title=$title sources=${sources.size} top=${top.quality}[${top.provider}] cdn=${top.isHttpCdn}")

                if (top.isHttpCdn && !top.directUrl.isNullOrBlank()) {
                    val info = ActiveStreamInfo(
                        infoHash = top.id,
                        fileIdx = 0,
                        fileName = top.filename ?: top.title,
                        fileSize = top.sizeBytes ?: 0L,
                        streamUrl = top.directUrl,
                        downloadedBytes = 0L,
                        downloadSpeedMbps = 0.0,
                        peersLive = 0,
                        progressPct = 0.0,
                        state = "ready",
                    )
                    synchronized(preloadLock) {
                        val cur = currentPreload
                        if (cur != null && cur.key == key && !cur.consumed) {
                            cur.activeStream = info
                            cur.timestampMs = System.currentTimeMillis()
                        }
                    }
                    // Tiny non-blocking edge/TLS warm ping (Range 0-0)
                    runCatching {
                        val reqBuilder = Request.Builder()
                            .url(top.directUrl)
                            .header("Range", "bytes=0-0")
                            .get()
                        top.httpHeadersMap().forEach { (k, v) -> reqBuilder.header(k, v) }
                        http.newCall(reqBuilder.build()).execute().close()
                    }
                } else if (nativeReady && top.infoHash.length == 40) {
                    val started = startStream(top)
                    val keep: Boolean
                    synchronized(preloadLock) {
                        val cur = currentPreload
                        if (cur != null && cur.key == key && !cur.consumed) {
                            cur.activeStream = started
                            cur.timestampMs = System.currentTimeMillis()
                            keep = true
                        } else {
                            keep = false
                        }
                    }
                    if (!keep && started.infoHash.length == 40) {
                        stopStream(started.infoHash)
                    }
                }
            }.onFailure { err ->
                Log.d(TAG, "preloadMedia aborted/failed key=$key: ${err.message}")
            }
        }
        synchronized(preloadLock) {
            val cur = currentPreload
            if (cur != null && cur.key == key) {
                cur.job = job
            } else {
                job.cancel()
            }
        }
    }

    fun getPreloadedSources(key: String): List<StreamSource>? {
        synchronized(preloadLock) {
            val cur = currentPreload ?: return null
            if (cur.key != key) return null
            if (System.currentTimeMillis() - cur.timestampMs > PRELOAD_TTL_MS) return null
            return cur.sources
        }
    }

    fun consumePreloadedStream(key: String): Pair<StreamSource, ActiveStreamInfo>? {
        synchronized(preloadLock) {
            val cur = currentPreload ?: return null
            if (cur.key != key || cur.consumed) return null
            if (System.currentTimeMillis() - cur.timestampMs > PRELOAD_TTL_MS) return null
            val source = cur.topSource ?: return null
            val info = cur.activeStream ?: return null
            cur.consumed = true
            return source to info
        }
    }

    fun cancelPreload() {
        val jobToCancel: Job?
        val hashToStop: String?
        synchronized(preloadLock) {
            val prev = currentPreload
            currentPreload = null
            jobToCancel = prev?.job
            hashToStop = prev?.takeIf { !it.consumed }?.activeStream?.infoHash
                ?.takeIf { h -> h.length == 40 && prev.topSource?.isHttpCdn != true }
        }
        jobToCancel?.cancel()
        if (hashToStop != null) {
            bridgeScope.launch { stopStream(hashToStop) }
        }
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

    private fun discoverGenreLabel(genreId: Int): String = when (genreId) {
        28 -> "Action"
        12 -> "Adventure"
        16 -> "Animation"
        35 -> "Comedy"
        80 -> "Crime"
        99 -> "Documentary"
        18 -> "Drama"
        10751 -> "Family"
        14 -> "Fantasy"
        36 -> "History"
        27 -> "Horror"
        10402 -> "Music"
        9648 -> "Mystery"
        10749 -> "Romance"
        878 -> "Sci-Fi"
        53 -> "Thriller"
        10752 -> "War"
        37 -> "Western"
        10759 -> "Action & Adventure"
        10765 -> "Sci-Fi & Fantasy"
        else -> "Selected Genre"
    }

    private fun movieToTvGenreId(genreId: Int): Int = when (genreId) {
        28, 12 -> 10759
        878, 14 -> 10765
        else -> genreId
    }

    private fun tvToMovieGenreId(genreId: Int): Int = when (genreId) {
        10759 -> 28
        10765 -> 878
        else -> genreId
    }

    private fun regionFilterConfig(normRegion: String): Triple<String, String?, String?> = when (normRegion) {
        "korean", "kr" -> Triple("Korean", "with_origin_country", "KR")
        "japanese", "jp" -> Triple("Japanese", "with_origin_country", "JP")
        "asian" -> Triple("Asian", "with_original_language", "ko|ja|zh|th")
        "us", "usa" -> Triple("American", "with_origin_country", "US")
        "uk", "gb" -> Triple("British", "with_origin_country", "GB")
        "europe", "eu" -> Triple("European", "with_origin_country", "FR|DE|ES|IT|GB")
        "india", "in" -> Triple("Indian", "with_origin_country", "IN")
        "fr" -> Triple("French", "with_origin_country", "FR")
        "es" -> Triple("Spanish", "with_origin_country", "ES")
        "latam" -> Triple("Latin American", "with_origin_country", "MX|BR|AR|CO")
        else -> if (normRegion.length == 2 && normRegion.all { it.isLetter() }) {
            val cc = normRegion.uppercase()
            Triple(cc, "with_origin_country", cc)
        } else {
            Triple("", null, null)
        }
    }

    private fun discoverSpec(
        title: String,
        kind: String,
        genreIds: String? = null,
        regionParam: Pair<String, String>? = null,
        sort: String = "popularity.desc",
        minVotes: Int? = null,
        minRating: Double? = null,
        dateGte: String? = null,
        dateLte: String? = null,
        extra: Map<String, String> = emptyMap(),
        shuffle: Boolean = true,
    ): RowSpec {
        val datePrefix = if (kind == "tv") "first_air_date" else "primary_release_date"
        val params = buildList {
            if (!genreIds.isNullOrBlank()) add("with_genres=$genreIds")
            if (regionParam != null) add("${regionParam.first}=${regionParam.second}")
            add("sort_by=$sort")
            if (minVotes != null && minVotes > 0) add("vote_count.gte=$minVotes")
            if (minRating != null && minRating > 0.0) add("vote_average.gte=$minRating")
            if (!dateGte.isNullOrBlank()) add("$datePrefix.gte=$dateGte")
            if (!dateLte.isNullOrBlank()) add("$datePrefix.lte=$dateLte")
            extra.forEach { (k, v) -> if (v.isNotBlank()) add("$k=$v") }
        }.joinToString("&")
        return RowSpec(title = title, sourceKey = "discover:$kind?$params", shuffle = shuffle)
    }

    private fun eraWindow(normEra: String): Triple<String, String?, String?> = when (normEra) {
        "recent" -> Triple("Recent", "2023-01-01", null)
        "2020s" -> Triple("2020s", "2020-01-01", "2029-12-31")
        "2010s" -> Triple("2010s", "2010-01-01", "2019-12-31")
        "2000s" -> Triple("2000s", "2000-01-01", "2009-12-31")
        "90s" -> Triple("90s", "1990-01-01", "1999-12-31")
        "classics" -> Triple("Classic", null, "1999-12-31")
        else -> Triple("", null, null)
    }

    suspend fun getDiscoverRowsFeed(
        genreId: Int? = null,
        region: String = "all",
        era: String = "all",
        mood: String = "all",
    ): CategoryFeed {
        val normRegion = region.trim().lowercase().ifBlank { "all" }
        val normEra = era.trim().lowercase().ifBlank { "all" }
        val normMood = mood.trim().lowercase().ifBlank { "all" }
        val gid = genreId?.takeIf { it > 0 }
        val (regionLabel, rKey, rVal) = regionFilterConfig(normRegion)
        val regionParam = if (rKey != null && rVal != null) rKey to rVal else null
        val (eraLabel, eraGte, eraLte) = eraWindow(normEra)
        val prefix = listOf(eraLabel, regionLabel).filter { it.isNotBlank() }.joinToString(" ")
        val pfx = if (prefix.isNotBlank()) "$prefix " else ""

        val specs = buildList {
            if (gid != null) {
                val movieGid = tvToMovieGenreId(gid)
                val tvGid = movieToTvGenreId(gid)
                val gName = discoverGenreLabel(gid)
                val mg = movieGid.toString()
                val tg = tvGid.toString()
                val minVotesBase = if (regionParam != null) 40 else 200
                add(discoverSpec("Trending ${pfx}$gName", "movie", mg, regionParam, "popularity.desc", dateGte = eraGte, dateLte = eraLte, shuffle = false))
                add(discoverSpec("Top Rated ${pfx}$gName Movies", "movie", mg, regionParam, "vote_average.desc", minVotes = minVotesBase, dateGte = eraGte, dateLte = eraLte))
                add(discoverSpec("${pfx}$gName Series", "tv", tg, regionParam, "popularity.desc", dateGte = eraGte, dateLte = eraLte, shuffle = false))
                add(discoverSpec("Hidden ${pfx}$gName Gems", "movie", mg, regionParam, "vote_average.desc", minVotes = if (regionParam != null) 20 else 60, minRating = 7.2, dateGte = eraGte, dateLte = eraLte))
                if (normEra == "all") {
                    add(discoverSpec("Recent ${pfx}$gName Releases", "movie", mg, regionParam, "primary_release_date.desc", minVotes = 20, dateGte = "2022-01-01"))
                    add(discoverSpec("90s & 00s ${pfx}$gName Classics", "movie", mg, regionParam, "vote_count.desc", dateGte = "1990-01-01", dateLte = "2009-12-31"))
                }
                add(discoverSpec("Acclaimed ${pfx}$gName Series", "tv", tg, regionParam, "vote_average.desc", minVotes = if (regionParam != null) 20 else 100, dateGte = eraGte, dateLte = eraLte))
                val crossA = if (movieGid == 53) "80" else "53"
                val crossB = if (movieGid == 18) "12" else "18"
                add(discoverSpec("${pfx}$gName Thrillers & Suspense", "movie", "$mg,$crossA", regionParam, "popularity.desc", dateGte = eraGte, dateLte = eraLte))
                add(discoverSpec("${pfx}$gName Drama Picks", "movie", "$mg,$crossB", regionParam, "vote_average.desc", minVotes = if (regionParam != null) 15 else 80, dateGte = eraGte, dateLte = eraLte))
                add(discoverSpec("Fan-Favorite ${pfx}$gName", "movie", mg, regionParam, "vote_count.desc", dateGte = eraGte, dateLte = eraLte))
            } else if (regionParam != null) {
                val isKr = normRegion == "korean" || normRegion == "kr"
                val dramaLabel = if (isKr) "K-Drama" else "${regionLabel} Series"
                val mv = if (isKr || normRegion == "japanese" || normRegion == "jp") 40 else 60
                add(discoverSpec("Trending ${if (eraLabel.isNotBlank()) "$eraLabel " else ""}$dramaLabel", "tv", null, regionParam, "popularity.desc", dateGte = eraGte, dateLte = eraLte, shuffle = false))
                add(discoverSpec("Acclaimed ${pfx}Cinema", "movie", null, regionParam, "vote_average.desc", minVotes = mv, dateGte = eraGte, dateLte = eraLte))
                add(discoverSpec("${pfx}Thrillers", "movie", "53", regionParam, "popularity.desc", dateGte = eraGte, dateLte = eraLte))
                add(discoverSpec("${pfx}Action", "movie", "28", regionParam, "popularity.desc", dateGte = eraGte, dateLte = eraLte))
                add(discoverSpec("${pfx}Romance", "tv", "18,10749", regionParam, "popularity.desc", dateGte = eraGte, dateLte = eraLte))
                add(discoverSpec("${pfx}Sci-Fi & Mystery", "tv", "10765,9648", regionParam, "popularity.desc", dateGte = eraGte, dateLte = eraLte))
                add(discoverSpec("${pfx}Crime & Mystery", "movie", "80,9648", regionParam, "vote_average.desc", minVotes = 25, dateGte = eraGte, dateLte = eraLte))
                add(discoverSpec("${pfx}Horror", "movie", "27", regionParam, "popularity.desc", dateGte = eraGte, dateLte = eraLte))
                add(discoverSpec("Top Rated $dramaLabel", "tv", null, regionParam, "vote_average.desc", minVotes = 25, dateGte = eraGte, dateLte = eraLte))
                add(discoverSpec("Hidden ${pfx}Gems", "movie", null, regionParam, "vote_average.desc", minVotes = 20, minRating = 7.4, dateGte = eraGte, dateLte = eraLte))
                if (normEra == "all") {
                    add(discoverSpec("${regionLabel} Classics", "movie", null, regionParam, "vote_count.desc", dateLte = "2008-12-31"))
                    add(discoverSpec("New ${regionLabel} Hits", "movie", null, regionParam, "primary_release_date.desc", minVotes = 15, dateGte = "2023-01-01"))
                }
            } else if (normMood != "all" || normEra != "all") {
                val moodTitle = when (normMood) {
                    "hidden_gems" -> "Hidden Gems"
                    "award_winners" -> "Award Winners"
                    "feel_good" -> "Feel-Good"
                    "dark" -> "Dark & Gritty"
                    "mind_bending" -> "Mind-Bending"
                    "binge_worthy" -> "Binge-Worthy"
                    else -> eraLabel
                }
                when (normMood) {
                    "hidden_gems" -> {
                        add(discoverSpec("Under-the-Radar ${eraLabel} Movies".replace("  ", " "), "movie", null, null, "vote_average.desc", minVotes = 100, minRating = 7.5, dateGte = eraGte, dateLte = eraLte, shuffle = false))
                        add(discoverSpec("Forgotten ${eraLabel} Series".replace("  ", " "), "tv", null, null, "vote_average.desc", minVotes = 60, minRating = 7.7, dateGte = eraGte, dateLte = eraLte))
                        add(discoverSpec("Hidden Sci-Fi Gems", "movie", "878", null, "vote_average.desc", minVotes = 80, minRating = 7.2, dateGte = eraGte, dateLte = eraLte))
                        add(discoverSpec("Hidden Thriller Gems", "movie", "53", null, "vote_average.desc", minVotes = 80, minRating = 7.2, dateGte = eraGte, dateLte = eraLte))
                        add(discoverSpec("Indie Drama Standouts", "movie", "18", null, "vote_average.desc", minVotes = 80, minRating = 7.6, dateGte = eraGte, dateLte = eraLte))
                        add(discoverSpec("International Hidden Gems", "movie", null, "without_original_language" to "en", "vote_average.desc", minVotes = 80, minRating = 7.6, dateGte = eraGte, dateLte = eraLte))
                    }
                    "award_winners" -> {
                        add(discoverSpec("Critically Acclaimed ${eraLabel} Films".replace("  ", " "), "movie", null, null, "vote_average.desc", minVotes = 1000, dateGte = eraGte, dateLte = eraLte, shuffle = false))
                        add(discoverSpec("Prestige ${eraLabel} Drama".replace("  ", " "), "movie", "18", null, "vote_average.desc", minVotes = 700, dateGte = eraGte, dateLte = eraLte))
                        add(discoverSpec("Acclaimed Series", "tv", null, null, "vote_average.desc", minVotes = 400, dateGte = eraGte, dateLte = eraLte))
                        add(discoverSpec("Masterpiece Thrillers", "movie", "53", null, "vote_average.desc", minVotes = 500, dateGte = eraGte, dateLte = eraLte))
                        add(discoverSpec("Historical Epics", "movie", "36", null, "vote_average.desc", minVotes = 250, dateGte = eraGte, dateLte = eraLte))
                        add(discoverSpec("World Cinema Classics", "movie", null, "without_original_language" to "en", "vote_average.desc", minVotes = 400, dateGte = eraGte, dateLte = eraLte))
                    }
                    "feel_good" -> {
                        add(discoverSpec("Feel-Good Comedies", "movie", "35", null, "vote_average.desc", minVotes = 300, dateGte = eraGte, dateLte = eraLte, shuffle = false))
                        add(discoverSpec("Heartwarming Dramas", "movie", "18,10751", null, "popularity.desc", dateGte = eraGte, dateLte = eraLte))
                        add(discoverSpec("Uplifting Rom-Coms", "movie", "10749,35", null, "popularity.desc", dateGte = eraGte, dateLte = eraLte))
                        add(discoverSpec("Comfort TV Shows", "tv", "35", null, "vote_average.desc", minVotes = 150, dateGte = eraGte, dateLte = eraLte))
                        add(discoverSpec("Family Adventures", "movie", "12,10751", null, "popularity.desc", dateGte = eraGte, dateLte = eraLte))
                        add(discoverSpec("Feel-Good Animation", "movie", "16", null, "vote_average.desc", minVotes = 300, dateGte = eraGte, dateLte = eraLte))
                    }
                    "dark" -> {
                        add(discoverSpec("Dark Thrillers", "movie", "53", null, "vote_average.desc", minVotes = 300, dateGte = eraGte, dateLte = eraLte, shuffle = false))
                        add(discoverSpec("Gritty Crime Cinema", "movie", "80", null, "vote_average.desc", minVotes = 300, dateGte = eraGte, dateLte = eraLte))
                        add(discoverSpec("Prestige Dark TV", "tv", "80,18", null, "vote_average.desc", minVotes = 150, dateGte = eraGte, dateLte = eraLte))
                        add(discoverSpec("Psychological Horror", "movie", "27,9648", null, "popularity.desc", dateGte = eraGte, dateLte = eraLte))
                        add(discoverSpec("Neo-Noir & Mystery", "movie", "9648,80", null, "vote_average.desc", minVotes = 200, dateGte = eraGte, dateLte = eraLte))
                        add(discoverSpec("Dystopian Sci-Fi", "movie", "878,53", null, "vote_average.desc", minVotes = 250, dateGte = eraGte, dateLte = eraLte))
                    }
                    "mind_bending" -> {
                        add(discoverSpec("Mind-Bending Sci-Fi", "movie", "878,9648", null, "vote_average.desc", minVotes = 300, dateGte = eraGte, dateLte = eraLte, shuffle = false))
                        add(discoverSpec("Twist-Filled Thrillers", "movie", "53,9648", null, "vote_average.desc", minVotes = 300, dateGte = eraGte, dateLte = eraLte))
                        add(discoverSpec("Puzzle-Box Series", "tv", "10765,9648", null, "vote_average.desc", minVotes = 120, dateGte = eraGte, dateLte = eraLte))
                        add(discoverSpec("Surreal & Fantasy Films", "movie", "14,9648", null, "popularity.desc", dateGte = eraGte, dateLte = eraLte))
                        add(discoverSpec("Philosophical Drama", "movie", "18,878", null, "vote_average.desc", minVotes = 200, dateGte = eraGte, dateLte = eraLte))
                    }
                    "binge_worthy" -> {
                        add(discoverSpec("Binge-Worthy Dramas", "tv", "18", null, "vote_count.desc", dateGte = eraGte, dateLte = eraLte, shuffle = false))
                        add(discoverSpec("Addictive Crime Series", "tv", "80", null, "vote_average.desc", minVotes = 200, dateGte = eraGte, dateLte = eraLte))
                        add(discoverSpec("Miniseries Events", "tv", null, "with_type" to "2", "vote_average.desc", minVotes = 80, dateGte = eraGte, dateLte = eraLte))
                        add(discoverSpec("Action & Adventure Series", "tv", "10759", null, "popularity.desc", dateGte = eraGte, dateLte = eraLte))
                        add(discoverSpec("Sci-Fi Marathons", "tv", "10765", null, "vote_count.desc", dateGte = eraGte, dateLte = eraLte))
                    }
                    else -> {
                        add(discoverSpec("Popular $eraLabel Movies", "movie", null, null, "popularity.desc", dateGte = eraGte, dateLte = eraLte, shuffle = false))
                        add(discoverSpec("Top Rated $eraLabel Movies", "movie", null, null, "vote_average.desc", minVotes = 250, dateGte = eraGte, dateLte = eraLte))
                        add(discoverSpec("$eraLabel TV Hits", "tv", null, null, "popularity.desc", dateGte = eraGte, dateLte = eraLte))
                        add(discoverSpec("$eraLabel Action", "movie", "28", null, "vote_count.desc", dateGte = eraGte, dateLte = eraLte))
                        add(discoverSpec("$eraLabel Sci-Fi", "movie", "878", null, "vote_average.desc", minVotes = 150, dateGte = eraGte, dateLte = eraLte))
                        add(discoverSpec("$eraLabel Thrillers", "movie", "53", null, "vote_average.desc", minVotes = 150, dateGte = eraGte, dateLte = eraLte))
                        add(discoverSpec("$eraLabel Drama", "movie", "18", null, "vote_average.desc", minVotes = 200, dateGte = eraGte, dateLte = eraLte))
                        add(discoverSpec("$eraLabel Comedy", "movie", "35", null, "vote_count.desc", dateGte = eraGte, dateLte = eraLte))
                        add(discoverSpec("Best $eraLabel Series", "tv", null, null, "vote_average.desc", minVotes = 120, dateGte = eraGte, dateLte = eraLte))
                    }
                }
                if (moodTitle.isNotBlank() && normMood != "all") {
                    add(discoverSpec("More $moodTitle Picks", "movie", null, null, "popularity.desc", minVotes = 100, dateGte = eraGte, dateLte = eraLte))
                }
            } else {
                add(RowSpec("Trending Worldwide", "trending_all", shuffle = false))
                add(RowSpec("Popular Movies", "popular_movies"))
                add(RowSpec("Popular Series", "popular_tv"))
                add(RowSpec("Action Movies", "discover_movie:28"))
                add(RowSpec("Sci-Fi Movies", "discover_movie:878"))
                add(RowSpec("Thriller Movies", "discover_movie:53"))
                add(RowSpec("Fantasy Movies", "discover_movie:14"))
                add(RowSpec("Drama Series", "discover_tv:18"))
                add(RowSpec("Crime Series", "discover_tv:80"))
                add(RowSpec("Comedy Movies", "discover_movie:35"))
                add(RowSpec("Horror Movies", "discover_movie:27"))
                add(RowSpec("Mystery Series", "discover_tv:9648"))
                add(RowSpec("Korean Series", "korean_series"))
                add(RowSpec("Japanese Series", "japanese_series"))
                add(RowSpec("Asian Cinema", "asian_movies"))
                add(RowSpec("International Cinema", "international_movies"))
                add(RowSpec("Classic Films", "classics_movies"))
                add(RowSpec("Top Rated Movies", "top_rated_movies"))
                add(RowSpec("Top Rated Series", "top_rated_tv"))
            }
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
        activeAppLang = normalizeLang(settings.appLanguage)
        activePreferCdn = settings.useCdnFirst
        if (!nativeReady) return false
        val effectiveCacheMb = if (settings.lowStorageMode) {
            TvPreferences.LOW_STORAGE_CACHE_MB
        } else {
            settings.cacheLimitMb
        }
        val patch = HarborSettingsPatch(
            appLanguage = activeAppLang,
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
        logoCache.clear()
        runCatching {
            if (logoCacheFile.exists()) logoCacheFile.delete()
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
        cancelPreload()
        flushLogoCacheToDisk()
        if (nativeReady) {
            runCatching { VelvetNativeJni.nativeShutdown() }
        }
    }

    /**
     * Picks the best 4K HDR stream (preferring 4K + DV/HDR10+ + healthy seeders).
     */
    fun pickBest4kHdrStream(
        sources: List<StreamSource>,
        preferCdn: Boolean = activePreferCdn,
    ): StreamSource? {
        if (sources.isEmpty()) return null
        val pool = if (preferCdn) {
            sources.filter { it.isHttpCdn && !it.directUrl.isNullOrBlank() }
                .ifEmpty { sources.filter { it.isDebridCached } }
                .ifEmpty { sources }
        } else {
            sources
        }
        return pool.maxWithOrNull(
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
        val collectionId = raw.belongsToCollection?.id
        val collectionName = raw.belongsToCollection?.name?.trim()?.takeIf { it.isNotEmpty() }
        val collectionItems = if (collectionId != null) {
            runCatching {
                tmdbGet<TmdbCollectionResponse>("/collection/$collectionId")
                    .parts
                    .mapNotNull { it.toMediaItem("movie") }
                    .filterNot { it.mediaType == mediaType && it.id == id }
                    .sortedBy { it.releaseDate.orEmpty() }
            }.getOrDefault(emptyList())
        } else {
            emptyList()
        }
        val directors = buildList {
            if (mediaType == "tv") {
                raw.createdBy.forEach { if (it.name.isNotBlank() && size < 4) add(it.name.trim()) }
            }
            if (isEmpty()) {
                raw.credits?.crew?.forEach {
                    if (it.job.equals("Director", ignoreCase = true) && it.name.isNotBlank() && size < 4) {
                        add(it.name.trim())
                    }
                }
            }
        }.distinct()
        val studios = buildList {
            raw.productionCompanies.forEach { if (it.name.isNotBlank() && size < 4) add(it.name.trim()) }
            if (mediaType == "tv") {
                raw.networks.forEach { if (it.name.isNotBlank() && size < 4) add(it.name.trim()) }
            }
        }.distinct().take(4)
        val logoUrl = (directTmdbLogoUrlResult(mediaType, id, normalizeLang(activeAppLang)) as? LogoFetchResult.Found)?.url
        return MediaDetail(
            id = raw.id,
            mediaType = mediaType,
            imdbId = raw.imdbId ?: raw.externalIds?.imdbId,
            originalLanguage = raw.originalLanguage?.trim()?.lowercase()?.takeIf { it.isNotEmpty() },
            title = raw.title ?: raw.name ?: "Untitled",
            tagline = raw.tagline?.takeIf { it.isNotBlank() },
            overview = raw.overview.orEmpty(),
            posterUrl = raw.posterPath?.let { "$TMDB_POSTER$it" },
            backdropUrl = raw.backdropPath?.let { "$TMDB_BACKDROP$it" },
            logoUrl = logoUrl,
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
            collectionName = collectionName,
            collectionItems = collectionItems,
            directors = directors,
            studios = studios,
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

    private fun directTmdbLogoUrlResult(mediaType: String, id: Long, userLang: String): LogoFetchResult {
        val url = "$TMDB_BASE/$mediaType/$id/images".toHttpUrlOrNull()
            ?.newBuilder()
            ?.addQueryParameter("api_key", tmdbApiKey)
            ?.build()
            ?: return LogoFetchResult.TransientError
        val request = Request.Builder()
            .url(url)
            .header("User-Agent", "VelvetTV/0.1.0")
            .get()
            .build()
        var attempt = 0
        while (attempt < 2) {
            attempt++
            val res = runCatching { http.newCall(request).execute() }.getOrElse {
                return LogoFetchResult.TransientError
            }
            res.use { resp ->
                if (resp.code == 429 && attempt == 1) {
                    Thread.sleep(500L)
                    return@use
                }
                if (resp.code == 404) return LogoFetchResult.NoneConfirmed
                if (!resp.isSuccessful) return LogoFetchResult.TransientError
                val body = resp.body?.string().orEmpty()
                val raw = runCatching { json.decodeFromString<TmdbImagesResponse>(body) }
                    .getOrElse { return LogoFetchResult.TransientError }
                val normUser = normalizeLang(userLang)
                val best = raw.logos
                    .mapNotNull { entry ->
                        val fp = entry.filePath.trim()
                        if (!fp.startsWith("/")) return@mapNotNull null
                        val lower = fp.lowercase()
                        val extRank = when {
                            lower.endsWith(".png") -> 1
                            lower.endsWith(".webp") -> 0
                            else -> return@mapNotNull null
                        }
                        val iso = entry.iso6391?.trim()?.lowercase()?.takeIf { it.isNotEmpty() && it != "null" }
                        val langRank = when (iso) {
                            normUser -> 3
                            "en" -> 2
                            null -> 1
                            else -> 0
                        }
                        val wide = if (entry.aspectRatio >= 1.0 && entry.width >= 200) 1 else 0
                        Triple(langRank * 100 + extRank * 10 + wide, entry.voteAverage, entry)
                    }
                    .maxWithOrNull(compareBy({ it.first }, { it.second }, { it.third.voteCount }, { it.third.width }))
                    ?.let { "https://image.tmdb.org/t/p/w500${it.third.filePath.trim()}" }
                return if (best != null) LogoFetchResult.Found(best) else LogoFetchResult.NoneConfirmed
            }
        }
        return LogoFetchResult.TransientError
    }

    private fun directTmdbCategory(category: String, page: Int = 1): List<MediaItem> {
        val p = page.coerceIn(1, 25).toString()
        val trimmed = category.trim()
        if (trimmed.startsWith("discover:", ignoreCase = true)) {
            val rest = trimmed.substringAfter(':')
            val kindRaw = rest.substringBefore('?').trim().lowercase()
            val kind = if (kindRaw == "tv" || kindRaw == "series") "tv" else "movie"
            val qs = rest.substringAfter('?', "")
            val params = buildMap {
                put("include_adult", "false")
                put("page", p)
                qs.split('&').forEach { pair ->
                    val k = pair.substringBefore('=', "").trim()
                    val v = pair.substringAfter('=', "").trim()
                    if (k.isNotEmpty() && v.isNotEmpty()) put(k, v)
                }
            }
            return directTmdbList("/discover/$kind", kind, params)
        }
        val key = trimmed.lowercase()
        if (key.startsWith("rec:")) {
            val rest = key.removePrefix("rec:")
            val mtRaw = rest.substringBefore(':')
            val id = rest.substringAfter(':').toLongOrNull()
            if (id != null && id > 0) {
                val mt = if (mtRaw == "tv" || mtRaw == "series") "tv" else "movie"
                return directTmdbList("/$mt/$id/recommendations", mt, mapOf("page" to p))
            }
        }
        if (key.startsWith("similar:")) {
            val rest = key.removePrefix("similar:")
            val mtRaw = rest.substringBefore(':')
            val id = rest.substringAfter(':').toLongOrNull()
            if (id != null && id > 0) {
                val mt = if (mtRaw == "tv" || mtRaw == "series") "tv" else "movie"
                return directTmdbList("/$mt/$id/similar", mt, mapOf("page" to p))
            }
        }
        if (key.startsWith("discover_movie:") || key.startsWith("movie:")) {
            val gid = key.substringAfter(':')
            return directTmdbList("/discover/movie", "movie", mapOf("with_genres" to gid, "sort_by" to "popularity.desc", "page" to p))
        }
        if (key.startsWith("discover_tv:") || key.startsWith("tv:")) {
            val gid = key.substringAfter(':')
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
            .addQueryParameter("language", tmdbLanguageTag(activeAppLang))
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
        private const val LOGO_NONE_SENTINEL = "__NONE__"
        private const val LOGO_CACHE_FILE = "velvet_logo_cache.json"
        private const val LOGO_CACHE_TTL_MS = 7L * 24L * 60L * 60L * 1000L
        private const val PRELOAD_TTL_MS = 10L * 60L * 1000L
    }
}

private sealed class LogoFetchResult {
    data class Found(val url: String) : LogoFetchResult()
    data object NoneConfirmed : LogoFetchResult()
    data object TransientError : LogoFetchResult()
}

private data class PreloadState(
    val key: String,
    var job: Job?,
    var sources: List<StreamSource>?,
    var topSource: StreamSource?,
    var activeStream: ActiveStreamInfo?,
    var consumed: Boolean,
    var timestampMs: Long,
)

@Serializable
private data class LogoDiskEntry(
    val value: String,
    val ts: Long,
)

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
    @SerialName("original_language") val originalLanguage: String? = null,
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
    @SerialName("belongs_to_collection") val belongsToCollection: TmdbCollectionRef? = null,
    @SerialName("created_by") val createdBy: List<TmdbNamedRef> = emptyList(),
    @SerialName("production_companies") val productionCompanies: List<TmdbNamedRef> = emptyList(),
    val networks: List<TmdbNamedRef> = emptyList(),
)

@Serializable
private data class TmdbCollectionRef(val id: Long, val name: String = "")

@Serializable
private data class TmdbCollectionResponse(val parts: List<TmdbRawItem> = emptyList())

@Serializable
private data class TmdbNamedRef(val name: String = "")

@Serializable
private data class TmdbExternalIds(@SerialName("imdb_id") val imdbId: String? = null)

@Serializable
private data class TmdbGenre(val name: String)

@Serializable
private data class TmdbCredits(
    val cast: List<TmdbCast> = emptyList(),
    val crew: List<TmdbCrew> = emptyList(),
)

@Serializable
private data class TmdbCrew(val name: String = "", val job: String = "")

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
    val appLanguage: String = "en",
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

@Serializable
private data class OpenSubtitlesV3Response(
    val subtitles: List<OpenSubtitlesV3Entry> = emptyList(),
)

@Serializable
private data class OpenSubtitlesV3Entry(
    val id: String = "",
    val url: String = "",
    val lang: String = "",
    @SerialName("subtitleFileName") val subtitleFileName: String? = null,
    @SerialName("movieReleaseName") val movieReleaseName: String? = null,
)
